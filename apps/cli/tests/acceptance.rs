//! M0 host-level contracts, synthetic data only. No network or live credentials.
use std::{
    fs,
    path::Path,
    process::{Command, Output},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};
use tokio_util::sync::CancellationToken;
use wxt_domain::{DisplayReceipt, Phase, SessionKey, StudentProfile, Usage};
use wxt_engine::{
    Config, Engine, EngineError, Status,
    credentials::{CredentialReader, FakeCredentials},
    ledger::{
        Attempt, AttemptState, Limit, ProfileRepository, SettingsStore, StoreError, UsageLedger,
    },
    memory::MemoryStore,
    provider::{Generation, ModelCapabilities, ModelError, ModelProvider, ModelRequest},
    teaching::TeachingError,
};
use wxt_local::{DATABASE_FILE, SqliteStore};
use wxt_model::{MockModel, ReplayModel, Scenario};

const QUESTION: &str = "月光也能照出影子吗？";
const ANSWER: &str = "可以。月光照到物体时，背后有些地方接收到的光较少，就会出现影子。";
const SIMPLIFY: &str = "说简单点好吗？";
const SIMPLE: &str = "挡住月光的地方，地面会暗一些。";
const USAGE: Usage = Usage {
    input_tokens: 48,
    output_tokens: 33,
    cost_micros: 2,
};
const STUDENT_ID: &str = "synthetic-acceptance-profile";

fn profile() -> StudentProfile {
    StudentProfile {
        id: STUDENT_ID.into(),
        nickname: "小禾".into(),
        grade: 6,
        language: "zh-CN".into(),
        version: 1,
    }
}

async fn start<S: ProfileRepository + UsageLedger + 'static>(
    model: Arc<dyn ModelProvider>,
    db: Arc<S>,
    config: Config,
) -> (Engine, SessionKey) {
    let student = db.save_profile(profile()).await.unwrap();
    let engine = Engine::start_with_namespace(model, db, config, "acceptance".into()).unwrap();
    let session = engine.handle.open(student).await.unwrap();
    (engine, session)
}

fn replay() -> ReplayModel {
    ReplayModel::from_json(include_str!("../../../evals/fixtures/moon.json")).unwrap()
}

// Observe actual generation calls, never estimates. Check the follow-up at the
// provider boundary without retaining a second copy of the conversation.
struct Probe<M>(M, AtomicUsize);

impl<M: ModelProvider> ModelProvider for Probe<M> {
    fn capabilities(&self) -> ModelCapabilities {
        self.0.capabilities()
    }
    fn estimate_tokens(&self, request: &ModelRequest) -> u64 {
        self.0.estimate_tokens(request)
    }
    fn generate(&self, request: ModelRequest, token: CancellationToken) -> Generation<'_> {
        match self.1.fetch_add(1, Ordering::Relaxed) {
            0 => assert!(request.question == QUESTION && request.history.is_empty()),
            1 => {
                assert!(request.question == SIMPLIFY);
                assert_eq!(request.history.len(), 1);
                let previous = &request.history[0];
                assert!(previous.question == QUESTION && previous.answer == ANSWER);
            }
            _ => panic!("unexpected model request"),
        }
        self.0.generate(request, token)
    }
}

#[derive(Debug, PartialEq, Eq)]
struct ReplayResult {
    trace: Vec<Phase>,
    receipt: DisplayReceipt,
    status: Status,
    entry: Attempt,
    calls: usize,
    remaining: u64,
}

async fn run_replay<S: ProfileRepository + UsageLedger + 'static>(db: Arc<S>) -> ReplayResult {
    let model = Arc::new(Probe(replay(), AtomicUsize::new(0)));
    let config = Config {
        account_limit: Limit {
            max_cost_micros: 12,
            ..Limit::default()
        },
        ..Config::default()
    };
    let (engine, session) = start(model.clone(), db.clone(), config).await;
    let h = &engine.handle;
    let mut t = h.ask(&session, QUESTION).await.unwrap();
    assert_eq!(t.wait_ready().await.unwrap().phase, Phase::Ready);
    let shown = h.claim(&t.answer).await.unwrap();
    assert!(shown.body == ANSWER);
    let receipt = shown.receipt(Some(shown.body.len()));
    let status = h.confirm(receipt.clone()).await.unwrap();
    drop(shown);
    assert_eq!(t.wait_finished().await.unwrap(), status);
    assert_eq!(status.written, Some(ANSWER.len()));
    assert_eq!(h.snapshot().await.unwrap().confirmed_exchanges, 1);
    let trace = t.trace();
    assert_eq!(
        trace,
        [
            Phase::Created,
            Phase::Preparing,
            Phase::Generating,
            Phase::Reviewing,
            Phase::Ready,
            Phase::Displaying,
            Phase::Completed,
        ]
    );
    h.close(&session).await.unwrap();
    engine.shutdown().await.unwrap();
    let entry = db.get(t.attempt).await.unwrap().unwrap();
    assert_eq!(entry.state, AttemptState::Settled);
    assert_eq!(entry.actual, Some(USAGE));
    let calls = model.1.load(Ordering::Relaxed);
    assert_eq!(calls, 1);

    // Verify the real remaining budget using admission at both sides of the boundary.
    let mut probe = entry.reservation.clone();
    let remaining = probe.account_limit.max_cost_micros - USAGE.cost_micros;
    probe.attempt_id = "over-limit".into();
    probe.estimated.cost_micros = remaining + 1;
    assert_eq!(
        db.reserve(probe.clone()).await,
        Err(StoreError::BudgetExceeded)
    );
    probe.attempt_id = "exact-fit".into();
    probe.estimated.cost_micros = remaining;
    assert_eq!(
        db.reserve(probe.clone()).await.unwrap().state,
        AttemptState::Reserved
    );
    db.cancel(probe.attempt_id).await.unwrap();
    ReplayResult {
        trace,
        receipt: receipt.report,
        status,
        entry,
        calls,
        remaining,
    }
}

async fn close_db(db: Arc<SqliteStore>) {
    Arc::try_unwrap(db)
        .ok()
        .expect("SQLite handle leaked")
        .shutdown()
        .await
        .unwrap();
}

#[tokio::test]
async fn t01_same_namespace_replays_identically_in_memory_and_on_disk() {
    let expected = run_replay(Arc::new(MemoryStore::default())).await;
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(SqliteStore::open(dir.path()).unwrap());
    assert_eq!(run_replay(db.clone()).await, expected);
    close_db(db).await;
}

#[tokio::test]
async fn t02_simplification_transmits_the_confirmed_exchange_once() {
    let model = Arc::new(Probe(
        MockModel::new([
            Scenario::answer(ANSWER, USAGE),
            Scenario::answer(SIMPLE, USAGE),
        ]),
        AtomicUsize::new(0),
    ));
    let (engine, session) = start(
        model.clone(),
        Arc::new(MemoryStore::default()),
        Config::default(),
    )
    .await;
    let h = &engine.handle;
    for (question, expected) in [(QUESTION, ANSWER), (SIMPLIFY, SIMPLE)] {
        let mut t = h.ask(&session, question).await.unwrap();
        assert_eq!(t.wait_ready().await.unwrap().phase, Phase::Ready);
        let shown = h.claim(&t.answer).await.unwrap();
        assert!(shown.body == expected);
        h.confirm(shown.receipt(Some(shown.body.len())))
            .await
            .unwrap();
        drop(shown);
    }
    assert_eq!(model.1.load(Ordering::Relaxed), 2);
    assert_eq!(h.snapshot().await.unwrap().confirmed_exchanges, 2);
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn t05_insufficient_budget_never_reaches_the_provider_or_leaves_a_hold() {
    let db = Arc::new(MemoryStore::default());
    let model = Arc::new(MockModel::new([Scenario::answer(ANSWER, USAGE)]));
    let config = Config {
        student_limit: Limit {
            max_requests: 0,
            ..Limit::default()
        },
        ..Config::default()
    };
    let (engine, session) = start(model.clone(), db.clone(), config).await;
    let mut t = engine.handle.ask(&session, QUESTION).await.unwrap();
    let status = t.wait_finished().await.unwrap();
    assert_eq!(
        status.error,
        Some(EngineError::Storage(StoreError::BudgetExceeded))
    );
    assert!(engine.handle.claim(&t.answer).await.is_err());
    assert_eq!(model.call_count(), 0);
    assert_eq!(db.get(t.attempt).await.unwrap(), None);
    engine.shutdown().await.unwrap();
}

#[tokio::test]
async fn t06_no_prefix_leaks_from_refused_truncated_or_blocked_replies() {
    for (tail, phase, error) in [
        (
            r#"{"event":"refused"}"#,
            Phase::Blocked,
            EngineError::Model(ModelError::Refused),
        ),
        (
            r#"{"event":"truncated"}"#,
            Phase::Failed,
            EngineError::Model(ModelError::Truncated),
        ),
        (
            r#"{"event":"text","value":"[BLOCKED]"},{"event":"complete"}"#,
            Phase::Blocked,
            EngineError::Teaching(TeachingError::Blocked),
        ),
    ] {
        let frames = format!(
            r#"[{{"event":"start"}},{{"event":"text","value":"前半段看起来完整。"}},{tail}]"#
        );
        let model = Arc::new(ReplayModel::from_json(&frames).unwrap());
        let (engine, session) =
            start(model, Arc::new(MemoryStore::default()), Config::default()).await;
        let h = &engine.handle;
        let mut t = h.ask(&session, QUESTION).await.unwrap();
        let status = t.wait_ready().await.unwrap();
        assert_eq!(status.phase, phase);
        assert_eq!(status.error, Some(error));
        assert!(!t.trace().contains(&Phase::Ready));
        assert_eq!(
            t.trace().contains(&Phase::Reviewing),
            matches!(error, EngineError::Teaching(_))
        );
        assert!(h.claim(&t.answer).await.is_err());
        assert!(h.retry(&t.answer).await.is_err());
        assert_eq!(h.snapshot().await.unwrap().confirmed_exchanges, 0);
        engine.shutdown().await.unwrap();
    }
}

#[tokio::test]
async fn t07_exit_with_an_unclaimed_reply_keeps_only_the_charge() {
    let db = Arc::new(MemoryStore::default());
    let (engine, session) = start(Arc::new(replay()), db.clone(), Config::default()).await;
    let h = engine.handle.clone();
    let mut t = h.ask(&session, QUESTION).await.unwrap();
    assert_eq!(t.wait_ready().await.unwrap().phase, Phase::Ready);
    engine.shutdown().await.unwrap();
    assert_eq!(t.status().phase, Phase::Cancelled);
    assert!(!t.trace().contains(&Phase::Displaying));
    assert!(matches!(h.claim(&t.answer).await, Err(EngineError::Closed)));
    assert_eq!(
        db.get(t.attempt).await.unwrap().unwrap().actual,
        Some(USAGE)
    );
}

#[tokio::test]
async fn t08_wrong_version_and_previous_session_cannot_claim_or_confirm() {
    let (engine, session) = start(
        Arc::new(replay()),
        Arc::new(MemoryStore::default()),
        Config::default(),
    )
    .await;
    let h = &engine.handle;
    let mut t = h.ask(&session, QUESTION).await.unwrap();
    t.wait_ready().await.unwrap();
    let mut wrong = t.answer.clone();
    wrong.version = "other-version".into();
    assert!(matches!(h.claim(&wrong).await, Err(EngineError::Stale)));
    let shown = h.claim(&t.answer).await.unwrap();
    let receipt = shown.receipt(Some(ANSWER.len()));
    let mut forged = receipt.clone();
    forged.report.answer = wrong;
    assert_eq!(h.confirm(forged).await, Err(EngineError::Stale));
    assert_eq!(
        h.confirm(receipt.clone()).await.unwrap().phase,
        Phase::Completed
    );
    drop(shown);
    h.close(&session).await.unwrap();
    let next = h.open(profile()).await.unwrap();
    assert_ne!(session, next);
    assert!(matches!(
        h.ask(&session, QUESTION).await,
        Err(EngineError::Stale)
    ));
    assert!(matches!(h.claim(&t.answer).await, Err(EngineError::Stale)));
    assert_eq!(h.confirm(receipt).await, Err(EngineError::Stale));
    assert_eq!(h.snapshot().await.unwrap().confirmed_exchanges, 0);
    engine.shutdown().await.unwrap();
}

// Distinct ASCII sentinels for both sides of a confirmed, temporary conversation.
const PRIVATE_Q: &str = "synthetic-question-a61d8419c8";
const PRIVATE_A: &str = "synthetic-answer-762a59dda7";

fn contains(bytes: &[u8], needle: &str) -> bool {
    bytes.windows(needle.len()).any(|w| w == needle.as_bytes())
}

fn assert_private(bytes: &[u8]) {
    for marker in [PRIVATE_Q, PRIVATE_A, "offline-synthetic-73194"] {
        assert!(
            !contains(bytes, marker),
            "conversation marker persisted or logged"
        );
    }
}

fn scan(directory: &Path, expect_wal: bool) {
    assert!(directory.join(DATABASE_FILE).is_file());
    if expect_wal {
        let wal = directory.join(format!("{DATABASE_FILE}-wal"));
        assert!(wal.metadata().unwrap().len() > 0);
    }
    let mut dirs = vec![directory.to_owned()];
    let mut saw_id = false;
    while let Some(path) = dirs.pop() {
        for item in fs::read_dir(path).unwrap() {
            let item = item.unwrap();
            if item.file_type().unwrap().is_dir() {
                dirs.push(item.path());
                continue;
            }
            // Windows enforces byte range locks on live SQLite shared-memory
            // and ownership files. No application data is written to either.
            #[cfg(windows)]
            if expect_wal
                && (item.file_name() == "writer.lock"
                    || item.file_name().to_string_lossy().ends_with("-shm"))
            {
                continue;
            }
            let bytes = fs::read(item.path()).unwrap();
            assert_private(&bytes);
            saw_id |= contains(&bytes, STUDENT_ID);
        }
    }
    // Positive control: the scan must actually see a deliberately persisted record.
    assert!(saw_id, "missing profile in SQLite files");
}

async fn temporary_conversation(path: &Path, unclean_exit: bool) {
    let db = Arc::new(SqliteStore::open(path).unwrap());
    db.bind_credential("offline".into(), 73194).await.unwrap();
    let slot = db.credential_slot("offline".into()).await.unwrap().unwrap();
    let credential = FakeCredentials::new([73194]).read(slot).unwrap();
    assert!(credential.expose_secret() == "offline-synthetic-73194");
    assert_private(format!("{credential:?}").as_bytes());
    let model = Arc::new(MockModel::new([Scenario::answer(
        format!("月光会被挡住。{PRIVATE_A}"),
        USAGE,
    )]));
    let (engine, session) = start(model, db.clone(), Config::default()).await;
    let h = &engine.handle;
    let mut t = h
        .ask(&session, format!("为什么月光也能照出影子？{PRIVATE_Q}"))
        .await
        .unwrap();
    assert_eq!(t.wait_ready().await.unwrap().phase, Phase::Ready);
    let shown = h.claim(&t.answer).await.unwrap();
    assert!(shown.body.contains(PRIVATE_A));
    let status = h
        .confirm(shown.receipt(Some(shown.body.len())))
        .await
        .unwrap();
    drop(shown);
    assert_eq!(status.phase, Phase::Completed);
    assert_eq!(
        db.get(t.attempt).await.unwrap().unwrap().state,
        AttemptState::Settled
    );
    scan(path, true);
    if unclean_exit {
        // Only in the spawned test process. Skip all Rust destructors, including SQLite shutdown.
        std::process::exit(77);
    }
    h.close(&session).await.unwrap();
    engine.shutdown().await.unwrap();
    close_db(db).await;
    scan(path, false);
}

#[tokio::test]
async fn t09_db15_live_wal_and_normal_shutdown() {
    let dir = tempfile::tempdir().unwrap();
    temporary_conversation(dir.path(), false).await;
}

#[tokio::test]
async fn t09_db15_unclean_exit_and_reopen() {
    const CHILD: &str = "WXT_TEST_T09_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let path = std::env::current_dir().unwrap();
        assert!(fs::read_dir(&path).unwrap().next().is_none());
        temporary_conversation(&path, true).await;
        unreachable!();
    }
    let dir = tempfile::tempdir().unwrap();
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "t09_db15_unclean_exit_and_reopen", "--nocapture"])
        .current_dir(dir.path())
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert_private(&child.stdout);
    assert_private(&child.stderr);
    assert_eq!(child.status.code(), Some(77));
    scan(dir.path(), true);
    let db = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(
        db.get_profile(STUDENT_ID.into()).await.unwrap(),
        Some(profile())
    );
    db.shutdown().await.unwrap();
    scan(dir.path(), false);
}

fn cli(args: &[&str], fake_key: bool) -> Output {
    const KEY: &str = "fixture-only-no-live-key-b71d97d0";
    let dir = tempfile::tempdir().unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_wenxingtu"));
    cmd.args(args)
        .current_dir(dir.path())
        .env_remove("DEEPSEEK_API_KEY")
        .env_remove("OPENAI_API_KEY");
    for name in ["TMPDIR", "TMP", "TEMP"] {
        cmd.env(name, dir.path());
    }
    if fake_key {
        cmd.env("DEEPSEEK_API_KEY", KEY);
    }
    let output = cmd.output().unwrap();
    assert!(!contains(&output.stdout, KEY) && !contains(&output.stderr, KEY));
    assert!(
        fs::read_dir(dir.path()).unwrap().next().is_none(),
        "CLI left a file behind"
    );
    output
}

#[test]
fn demo_is_deterministic_with_or_without_a_key() {
    let first = cli(&["demo"], false);
    let second = cli(&["demo"], true);
    assert!(first.status.success() && second.status.success());
    assert!(first.stdout == second.stdout && first.stderr == second.stderr);
    let text = String::from_utf8(first.stdout).unwrap();
    for required in [
        "离线回放",
        QUESTION,
        ANSWER,
        "1 次模拟调用",
        "输入 48 / 输出 33",
    ] {
        assert!(text.contains(required));
    }
}

#[test]
fn cancelled_demo_reports_late_usage_and_zero_answer_bytes() {
    let output = cli(&["demo", "cancel"], true);
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("回答写出 0 字节") && text.contains("输入 48 / 输出 14"));
    assert!(!text.contains("老师") && !text.contains("这段已取消的回答"));
}

#[test]
fn cli_help_and_unknown_arguments_never_run_demo() {
    for (arg, exit) in [("--help", 0), ("--invalid-option", 2)] {
        let output = cli(&[arg], true);
        assert_eq!(output.status.code(), Some(exit));
        let text = [output.stdout, output.stderr].concat();
        assert!(contains(&text, "wenxingtu demo"));
        assert!(!contains(&text, QUESTION) && !contains(&text, ANSWER));
    }
}
