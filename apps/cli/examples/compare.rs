//! Paid M1 experiment. Exactly one fixed synthetic topic, never stdin or profile history.
//! cargo run --frozen -p wxt-cli --example compare -- --allow-deepseek --key-file PATH --data-dir DIR
use std::{
    error::Error,
    ffi::OsString,
    io::{self, Write},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use tokio_util::sync::CancellationToken;
use wxt_domain::{Phase, StudentProfile};
use wxt_engine::{
    Config, Engine, EngineHandle,
    ledger::{Limit, ProfileRepository, UsageLedger},
    provider::{
        Exchange, Generation, ModelCapabilities, ModelError, ModelProvider, ModelRequest,
        ModelResponse,
    },
    teaching::{TeachingInput, TeachingPolicy, local_reply},
};
use wxt_local::{SqliteStore, credentials::read_key_file};
use wxt_model::{DeepSeek, DeepSeekModel};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const MODEL: DeepSeekModel = DeepSeekModel::Flash;
const MAX_OUTPUT: u64 = 384;
const ACCOUNT: &str = "deepseek";
const QUESTION: &str =
    "按更正后的条件，船从河里开到海里，浮力和吃水深度各怎样变化？请用两句话解释原因，不用公式。";
const CORRECTION: &str = "更正一下，途中没有卸货也没装货，船和货物的总重没变。";
const LIMIT: Limit = Limit {
    max_cost_micros: 300_000,
    max_requests: 15,
    max_tokens: i64::MAX as u64,
};

fn paths(args: &[OsString]) -> Result<(PathBuf, PathBuf)> {
    if let [allow, key, file, dir, path] = args
        && allow == "--allow-deepseek"
        && key == "--key-file"
        && dir == "--data-dir"
        && [file, path]
            .iter()
            .all(|p| !p.is_empty() && !p.to_string_lossy().starts_with("--"))
    {
        return Ok((file.into(), path.into()));
    }
    Err("仅接受 --allow-deepseek --key-file PATH --data-dir DIR。固定 3 次合成提问，服务商可能收费。".into())
}

fn student() -> StudentProfile {
    StudentProfile {
        id: "system-compare-m1".into(),
        nickname: "合成对照".into(),
        grade: 5,
        language: "zh-CN".into(),
        version: 1,
    }
}

// Each arm begins with the same fixed transcript. The control retains the
// entire education/safety policy. Only the pedagogical instructions vary.
fn arms(model: &DeepSeek, profile: &StudentProfile) -> Result<[ModelRequest; 3]> {
    let history: Vec<_> = [
        (
            "同一艘船从河里开到海里，两处水面平静，船都自由浮稳了。",
            "我们比较船在两处浮稳后的情况。",
        ),
        ("船在途中卸了一些货。", "先记下这条条件。"),
        ("海水有颜色吗？", "大片海水看上去常是蓝色的。"),
        (CORRECTION, "明白，按你最新的说法，船与货物的总重量不变。"),
        ("河水是淡水，海水更密。", "同样体积的海水比淡水更重。"),
    ]
    .into_iter()
    .map(|(q, a)| Exchange {
        question: q.into(),
        answer: a.into(),
    })
    .collect();
    let policy = TeachingPolicy::bundled()?;
    // A and B also send turns that C can omit. Check every supplied exchange.
    for turn in &history {
        if local_reply(&turn.question).is_some() {
            return Err("合成问题未通过审核。".into());
        }
        policy.review(&turn.answer)?;
    }
    let selected = policy.prepare(
        model,
        "planning-only".into(),
        TeachingInput {
            student: profile,
            history: &history,
            question: QUESTION,
            max_output_tokens: MAX_OUTPUT,
        },
    )?;
    if selected.history.len() >= history.len()
        || !selected.history.iter().any(|e| e.question == CORRECTION)
    {
        return Err("合成问题的上下文条件未满足。".into());
    }
    let mut taught = selected.clone();
    taught.history = history;
    let mut basic = taught.clone();
    let (_, rules) = include_str!("../../../resources/policies/education.txt")
        .split_once('\n')
        .ok_or("缺少基础安全规则。")?;
    basic.system = format!(
        "{}\n年级参考为 5 年级。请用简体中文作答。",
        rules.trim_end()
    );
    Ok([basic, taught, selected])
}

// Identical transformation for token estimates, ledger admission and dispatch.
// The example cannot forward a different question or issue a second attempt.
struct Arm {
    provider: Arc<DeepSeek>,
    template: ModelRequest,
    sent: AtomicBool,
}
impl Arm {
    fn mapped(&self, r: &ModelRequest) -> Option<ModelRequest> {
        (r.question == QUESTION && r.history.is_empty() && r.max_output_tokens == MAX_OUTPUT).then(
            || ModelRequest {
                attempt_id: r.attempt_id.clone(),
                ..self.template.clone()
            },
        )
    }
}
impl ModelProvider for Arm {
    fn model_id(&self) -> Option<&'static str> {
        self.provider.model_id()
    }
    fn capabilities(&self) -> ModelCapabilities {
        self.provider.capabilities()
    }
    fn estimate_tokens(&self, r: &ModelRequest) -> u64 {
        self.mapped(r)
            .map_or(u64::MAX, |fixed| self.provider.estimate_tokens(&fixed))
    }
    fn max_cost_micros(&self, input: u64, output: u64) -> Option<u64> {
        self.provider.max_cost_micros(input, output)
    }
    fn generate(&self, r: ModelRequest, c: CancellationToken) -> Generation<'_> {
        if let Some(fixed) = self.mapped(&r)
            && !self.sent.swap(true, Ordering::AcqRel)
        {
            return self.provider.generate(fixed, c);
        }
        Box::pin(async {
            ModelResponse {
                result: Err(ModelError::InvalidRequest),
                usage: None,
            }
        })
    }
}

async fn trial(
    db: &Arc<SqliteStore>,
    provider: &Arc<DeepSeek>,
    profile: &StudentProfile,
    template: ModelRequest,
) -> Result<()> {
    let entries = template.history.len();
    let arm = Arc::new(Arm {
        provider: provider.clone(),
        template,
        sent: AtomicBool::new(false),
    });
    let engine = Engine::start(
        arm,
        db.clone(),
        Config {
            account: ACCOUNT.into(),
            model: MODEL.id().into(),
            remote_student: Some(profile.id.clone()),
            account_limit: LIMIT,
            student_limit: LIMIT,
            output_tokens: MAX_OUTPUT,
            ..Default::default()
        },
    )?;
    let result = run_turn(&engine.handle, db, provider, profile, entries).await;
    engine.shutdown().await?;
    result
}

async fn run_turn(
    h: &EngineHandle,
    db: &SqliteStore,
    provider: &DeepSeek,
    profile: &StudentProfile,
    entries: usize,
) -> Result<()> {
    let session = h.open(profile.clone()).await?;
    let start = Instant::now();
    let mut ticket = h.ask(&session, QUESTION).await?;
    let status = tokio::select! {
        biased;
        _ = tokio::signal::ctrl_c() => { ticket.cancel(); ticket.wait_finished().await? },
        status = ticket.wait_ready() => status?,
    };
    if status.phase != Phase::Ready {
        return Err(format!(
            "本组未通过，停止后续调用。{:?} {:?}",
            status.phase, status.error
        )
        .into());
    }
    let grant = h.claim(&ticket.answer).await?;
    if grant.stop_requested() {
        return Err("回答已失效。".into());
    }
    let ready = start.elapsed().as_millis();
    let mut out = io::stdout();
    let written = writeln!(out, "{}", grant.body).and_then(|_| out.flush());
    let receipt = grant.receipt(written.as_ref().ok().map(|_| grant.body.len()));
    drop(grant);
    let reported = h.confirm(receipt).await?;
    written?;
    if reported.phase != Phase::Completed {
        return Err("回答未完整写出。".into());
    }
    let elapsed = start.elapsed().as_millis();
    let attempt = db
        .get(ticket.attempt.clone())
        .await?
        .ok_or("缺少账本记录。")?;
    let actual = attempt.actual.ok_or("用量待核对，停止后续调用。")?;
    let diagnostics = provider
        .diagnostics(&ticket.attempt)
        .ok_or("缺少调用诊断。")?;
    println!(
        "上文 {entries} 轮 · 首块 {} ms · 审核后就绪 {ready} ms · 全程 {elapsed} ms · 输入 {} / 输出 {} Token · 峰值估算 {} 微元",
        diagnostics
            .first_chunk_ms
            .map_or_else(|| "未知".into(), |n| n.to_string()),
        actual.input_tokens,
        actual.output_tokens,
        actual.cost_micros
    );
    h.close(&session).await?;
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let (file, dir) = paths(&std::env::args_os().skip(1).collect::<Vec<_>>())?;
    let model = Arc::new(DeepSeek::new(read_key_file(&file)?, MODEL));
    let profile = student();
    let plans = arms(&model, &profile)?;
    let db = Arc::new(SqliteStore::open(dir)?);
    let result = compare(&db, &model, &profile, plans).await;
    Arc::try_unwrap(db)
        .map_err(|_| "数据库仍被占用。")?
        .shutdown()
        .await?;
    result
}

// Check all three calls against the stricter of the persisted CLI policy
// and our experiment cap. The ledger rechecks every reservation atomically.
async fn preflight(db: &SqliteStore, model: &DeepSeek, plans: &[ModelRequest; 3]) -> Result<()> {
    let (fen, requests) = db.limits(ACCOUNT.into(), None, None).await?;
    let used = db.usage(ACCOUNT.into(), None).await?;
    let count = used.confirmed_requests + used.reserved_requests + used.pending_requests;
    let held = used.confirmed.cost_micros + used.pending.cost_micros + used.reserved.cost_micros;
    let projected = plans.iter().fold(held, |sum, p| {
        sum.saturating_add(MODEL.estimate_cost(model.estimate_tokens(p), MAX_OUTPUT))
    });
    if count + 3 > LIMIT.max_requests.min(requests)
        || projected > LIMIT.max_cost_micros.min(fen * 10_000)
    {
        return Err("当前目录的 DeepSeek 额度不足以运行完整对照，未发起请求。".into());
    }
    Ok(())
}

async fn compare(
    db: &Arc<SqliteStore>,
    model: &Arc<DeepSeek>,
    profile: &StudentProfile,
    plans: [ModelRequest; 3],
) -> Result<()> {
    preflight(db, model, &plans).await?;
    db.save_profile(profile.clone()).await?;
    println!(
        "向 DeepSeek 的 deepseek-flash 发送固定合成问题与上文，三组各一次。服务商可能留存并收费。目录累计限额至多 30 分、15 次。\n{QUESTION}"
    );
    let labels = [
        "A 基础安全规则与完整上文",
        "B 教学提示与完整上文",
        "C 教学提示与必要上文",
    ];
    for (label, template) in labels.into_iter().zip(plans) {
        println!("\n{label}");
        trial(db, model, profile, template).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use wxt_engine::credentials::Credential;

    #[test]
    fn only_the_fixed_explicit_invocation_is_accepted() {
        let mut args = [
            "--allow-deepseek",
            "--key-file",
            "fake",
            "--data-dir",
            "tmp",
        ]
        .map(OsString::from)
        .to_vec();
        assert!(paths(&args).is_ok());
        assert!(paths(&args[1..]).is_err());
        args.push("--model".into());
        assert!(paths(&args).is_err());
    }

    #[tokio::test]
    async fn lower_shared_limits_block_the_whole_experiment() {
        let dir = tempfile::tempdir().unwrap();
        let db = SqliteStore::open(dir.path()).unwrap();
        let model = DeepSeek::new(Credential::new("synthetic".into()).unwrap(), MODEL);
        let plans = arms(&model, &student()).unwrap();
        db.limits(ACCOUNT.into(), Some(30), Some(2)).await.unwrap();
        assert!(preflight(&db, &model, &plans).await.is_err());
        db.limits(ACCOUNT.into(), Some(1), Some(15)).await.unwrap();
        assert!(preflight(&db, &model, &plans).await.is_err());
        db.limits(ACCOUNT.into(), Some(30), Some(15)).await.unwrap();
        preflight(&db, &model, &plans).await.unwrap();
        db.shutdown().await.unwrap();
    }

    #[test]
    fn one_transcript_same_question_and_correction_across_arms() {
        let provider = Arc::new(DeepSeek::new(
            Credential::new("synthetic".into()).unwrap(),
            MODEL,
        ));
        let [a, b, c] = arms(&provider, &student()).unwrap();
        assert!(a.history == b.history && b.history.len() > c.history.len());
        assert!(a.system != b.system && b.system == c.system);
        for template in [a, b, c] {
            assert_eq!(template.question, QUESTION);
            assert!(template.history.iter().any(|e| e.question == CORRECTION));
            assert!(!template.system.contains("合成对照"));
            let expected = provider.estimate_tokens(&template);
            let mut original = template.clone();
            original.history.clear();
            original.attempt_id = "real-attempt".into();
            let arm = Arm {
                provider: provider.clone(),
                template,
                sent: AtomicBool::new(false),
            };
            assert_eq!(arm.estimate_tokens(&original), expected);
            assert_eq!(
                arm.mapped(&original).unwrap().attempt_id,
                original.attempt_id
            );
            original.question = "不得发送".into();
            assert!(arm.mapped(&original).is_none());
        }
    }
}
