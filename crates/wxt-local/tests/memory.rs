//! Synthetic, isolated SQLite databases. No models, network, or credentials.
use rusqlite::Connection;
use std::{fs, path::Path};
use tempfile::tempdir;
use wxt_domain::StudentProfile;
use wxt_engine::ledger::{ProfileRepository, StoreError};
use wxt_learning::{Kind, Source, Support, project};
use wxt_local::{
    DATABASE_FILE, SqliteStore,
    memory::{ConfirmedTurn, Correction},
};

async fn setup(path: &Path) -> SqliteStore {
    let db = SqliteStore::open(path).unwrap();
    for key in ["a", "b"] {
        db.save_profile(StudentProfile {
            id: key.into(),
            nickname: "小禾".into(),
            grade: 6,
            language: "zh-CN".into(),
            version: 1,
        })
        .await
        .unwrap();
    }
    db
}

fn turn(id: &str) -> ConfirmedTurn {
    ConfirmedTurn {
        turn_id: id.into(),
        branch: "main".into(),
        version: format!("{id}-answer"),
        question: "同一艘船总重不变，在两处都自由静止漂浮，因为浮力等于重力，所以浮力不变。".into(),
        answer: "船漂浮时，浮力与重力平衡。".into(),
        prior_hint: false,
    }
}

#[tokio::test]
async fn recording_scope_is_a_live_per_profile_capability() {
    let x = tempdir().unwrap();
    let y = tempdir().unwrap();
    let db = setup(x.path()).await;
    let other = setup(y.path()).await;
    assert!(matches!(
        db.begin_memory("unknown".into()).await,
        Err(StoreError::NotFound)
    ));
    let first = db.begin_memory("a".into()).await.unwrap();
    let _other_grant = other.begin_memory("a".into()).await.unwrap();
    assert_eq!(
        other.record_turn(&first, turn("x")).await,
        Err(StoreError::Conflict)
    );
    let current = db.begin_memory("a".into()).await.unwrap();
    db.end_memory(&first).await.unwrap();
    assert_eq!(
        db.record_turn(&first, turn("x")).await,
        Err(StoreError::Conflict)
    );
    db.record_turn(&current, turn("a1")).await.unwrap();
    db.end_memory(&current).await.unwrap();
    db.end_memory(&current).await.unwrap();
    assert_eq!(
        db.record_turn(&current, turn("x")).await,
        Err(StoreError::Conflict)
    );
    let last = db.begin_memory("a".into()).await.unwrap();
    db.shutdown().await.unwrap();

    let reopened = SqliteStore::open(x.path()).unwrap();
    let raw = Connection::open(x.path().join(DATABASE_FILE)).unwrap();
    assert_eq!(
        raw.query_row(
            "SELECT count(*) FROM memory_permissions WHERE active=1",
            [],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        0
    );
    assert_eq!(
        reopened.record_turn(&last, turn("x")).await,
        Err(StoreError::Conflict)
    );
    assert_eq!(reopened.count_records("a".into()).await.unwrap(), 1);
    assert!(reopened.history("b".into(), 20).await.unwrap().is_empty());
    assert_eq!(reopened.drain_learning("a".into(), 1).await.unwrap(), 1);
}

#[tokio::test]
async fn bounded_history_resumes_only_the_selected_student_branch_and_cutoff() {
    let dir = tempdir().unwrap();
    let db = setup(dir.path()).await;
    let a = db.begin_memory("a".into()).await.unwrap();
    let b = db.begin_memory("b".into()).await.unwrap();
    let first = db.record_turn(&a, turn("t1")).await.unwrap();
    let mut side = turn("side");
    side.branch = "light".into();
    let side = db.record_turn(&a, side).await.unwrap();
    db.record_turn(&b, turn("t1")).await.unwrap();
    let target = db.record_turn(&a, turn("t2")).await.unwrap();
    let last = db.record_turn(&a, turn("t3")).await.unwrap();
    let visible = db.history("a".into(), 2).await.unwrap();
    assert_eq!([visible[0].id, visible[1].id], [last, target]);
    assert!(!format!("{visible:?}").contains("浮力"));
    let resumed = db.resume("a".into(), target, 8).await.unwrap();
    assert_eq!(resumed[1].branch_position, 2);
    assert_eq!(
        resumed.iter().map(|r| r.id).collect::<Vec<_>>(),
        [first, target]
    );
    assert_eq!(db.resume("a".into(), side, 8).await.unwrap().len(), 1);
    assert_eq!(
        db.resume("b".into(), target, 8).await,
        Err(StoreError::NotFound)
    );
    assert_eq!(db.history("a".into(), 0).await, Err(StoreError::Invalid));
    assert_eq!(
        db.resume("a".into(), target, usize::MAX).await,
        Err(StoreError::Invalid)
    );
}

#[tokio::test]
async fn input_and_restored_text_reject_untrusted_terminal_controls() {
    let dir = tempdir().unwrap();
    let db = setup(dir.path()).await;
    let a = db.begin_memory("a".into()).await.unwrap();
    for field in ["", " ", "X\u{1b}[2J", "Y\u{202e}Z", "A\u{007f}"] {
        let mut invalid = turn("bad");
        invalid.answer = field.into();
        assert_eq!(db.record_turn(&a, invalid).await, Err(StoreError::Invalid));
    }
    let id = db.record_turn(&a, turn("ok")).await.unwrap();
    assert_eq!(
        db.correct("a".into(), id, 1, Correction::Replace("\u{001b}".into()))
            .await,
        Err(StoreError::Invalid)
    );
    db.shutdown().await.unwrap();
    let raw = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    raw.execute(
        "UPDATE learning_sources SET question=?1",
        ["unsafe\u{1b}[2J"],
    )
    .unwrap();
    drop(raw);
    let db = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(db.history("a".into(), 20).await, Err(StoreError::Corrupt));
    assert_eq!(db.record("a".into(), id).await, Err(StoreError::Corrupt));
    assert_eq!(
        db.drain_learning("a".into(), 1).await,
        Err(StoreError::Corrupt)
    );
    assert_eq!(db.forget("a".into(), None).await.unwrap(), 1);
}

#[tokio::test]
async fn db17_db18_lost_acknowledgment_and_concurrent_wakeups_are_idempotent() {
    let dir = tempdir().unwrap();
    let db = setup(dir.path()).await;
    let a = db.begin_memory("a".into()).await.unwrap();
    let id = db.record_turn(&a, turn("t1")).await.unwrap();
    assert_eq!(db.record_turn(&a, turn("t1")).await.unwrap(), id);
    let mut changed = turn("t1");
    changed.answer.push_str("重复引用");
    assert_eq!(db.record_turn(&a, changed).await, Err(StoreError::Conflict));
    db.shutdown().await.unwrap();
    let db = SqliteStore::open(dir.path()).unwrap();
    let (a, b) = tokio::join!(
        db.drain_learning("a".into(), 8),
        db.drain_learning("a".into(), 8)
    );
    assert_eq!(a.unwrap() + b.unwrap(), 1);
    let observations = db.evidence("a".into()).await.unwrap();
    let buoyancy = observations
        .iter()
        .filter(|(n, e)| *n == id && e.key == "buoyancy")
        .collect::<Vec<_>>();
    assert_eq!(buoyancy.len(), 2);
    assert_ne!(buoyancy[0].1.source, buoyancy[1].1.source);
    assert!(
        observations
            .iter()
            .any(|(_, item)| item.kind == Kind::Relation)
    );
    assert_eq!(db.drain_learning("a".into(), 8).await.unwrap(), 0);
    assert_eq!(db.evidence("a".into()).await.unwrap(), observations);
}

#[tokio::test]
async fn db19_upgrading_extractor_replaces_a_single_contribution() {
    let dir = tempdir().unwrap();
    let db = setup(dir.path()).await;
    let a = db.begin_memory("a".into()).await.unwrap();
    db.record_turn(&a, turn("t1")).await.unwrap();
    db.drain_learning("a".into(), 8).await.unwrap();
    let before = db.evidence("a".into()).await.unwrap();
    assert!(!before.is_empty());
    db.shutdown().await.unwrap();
    let raw = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    raw.execute(
        "UPDATE learning_events SET extractor=?",
        [wxt_learning::EXTRACTOR_VERSION - 1],
    )
    .unwrap();
    drop(raw);
    let db = SqliteStore::open(dir.path()).unwrap();
    assert!(db.evidence("a".into()).await.unwrap().is_empty());
    assert_eq!(db.drain_learning("a".into(), 8).await.unwrap(), 1);
    assert_eq!(db.evidence("a".into()).await.unwrap(), before);
}

#[tokio::test]
async fn quotation_and_text_corrections_retract_previous_inferences_immediately() {
    let dir = tempdir().unwrap();
    let db = setup(dir.path()).await;
    let a = db.begin_memory("a".into()).await.unwrap();
    let id = db.record_turn(&a, turn("t1")).await.unwrap();
    db.drain_learning("a".into(), 8).await.unwrap();
    let before = db.evidence("a".into()).await.unwrap();
    assert!(
        before
            .iter()
            .any(|(_, e)| e.source == Source::Student && e.support == Support::Independent)
    );
    for _ in 0..2 {
        db.correct("a".into(), id, 1, Correction::Quoted)
            .await
            .unwrap();
    }
    assert_eq!(db.record("a".into(), id).await.unwrap().revision, 2);
    assert!(db.evidence("a".into()).await.unwrap().is_empty());
    assert_eq!(
        db.record_turn(&a, turn("t1")).await,
        Err(StoreError::Conflict)
    );
    assert_eq!(db.drain_learning("a".into(), 8).await.unwrap(), 1);
    let quoted = db.evidence("a".into()).await.unwrap();
    assert_eq!(quoted.len(), before.len());
    for (n, e) in quoted {
        if e.source == Source::Teacher {
            assert!(before.contains(&(n, e)));
        } else {
            assert_eq!(e.support, Support::Quoted);
        }
    }
    for _ in 0..2 {
        db.correct(
            "a".into(),
            id,
            2,
            Correction::Replace("水蒸气遇冷凝结成水珠。".into()),
        )
        .await
        .unwrap();
    }
    let record = db.record("a".into(), id).await.unwrap();
    assert!(record.answer.is_empty() && record.version.is_empty() && record.quoted);
    assert_eq!(record.revision, 3);
    db.drain_learning("a".into(), 8).await.unwrap();
    let replaced = db.evidence("a".into()).await.unwrap();
    assert!(replaced.iter().any(|(_, e)| e.key == "condensation"));
    assert!(
        replaced
            .iter()
            .all(|(_, e)| e.source == Source::Student && e.key != "buoyancy")
    );
}

#[tokio::test]
async fn db22_db23_db25_single_and_bulk_deletion_retract_only_the_owner_and_source() {
    let dir = tempdir().unwrap();
    let db = setup(dir.path()).await;
    let a = db.begin_memory("a".into()).await.unwrap();
    let b = db.begin_memory("b".into()).await.unwrap();
    let id = db.record_turn(&a, turn("one")).await.unwrap();
    let second = db.record_turn(&a, turn("two")).await.unwrap();
    db.record_turn(&b, turn("one")).await.unwrap();
    for student in ["a", "b"] {
        db.drain_learning(student.into(), 8).await.unwrap();
    }
    let original = db.evidence("b".into()).await.unwrap();
    assert!(!original.is_empty());
    assert_eq!(db.forget("b".into(), Some(id)).await.unwrap(), 0);
    assert_eq!(
        db.correct("b".into(), id, 1, Correction::Quoted).await,
        Err(StoreError::NotFound)
    );
    assert_eq!(db.forget("a".into(), Some(id)).await.unwrap(), 1);
    assert_eq!(db.forget("a".into(), Some(id)).await.unwrap(), 0);
    assert_eq!(
        db.record_turn(&a, turn("late")).await,
        Err(StoreError::Conflict)
    );
    let resumed = db.resume("a".into(), second, 8).await.unwrap();
    assert_eq!(resumed.len(), 1);
    assert_eq!(resumed[0].branch_position, 2);
    let active = db.evidence("a".into()).await.unwrap();
    assert!(!active.is_empty() && active.iter().all(|(n, _)| *n == second));
    assert_eq!(db.forget("a".into(), None).await.unwrap(), 1);
    assert_eq!(db.count_records("a".into()).await.unwrap(), 0);
    assert_eq!(db.rebuild("a".into()).await.unwrap(), 0);
    assert!(db.evidence("a".into()).await.unwrap().is_empty());
    db.shutdown().await.unwrap();
    let db = SqliteStore::open(dir.path()).unwrap();
    let a = db.begin_memory("a".into()).await.unwrap();
    assert_eq!(
        db.record_turn(&a, turn("one")).await,
        Err(StoreError::Conflict)
    );
    assert!(db.record_turn(&a, turn("new")).await.unwrap() > second);
    assert_eq!(db.evidence("b".into()).await.unwrap(), original);
}

#[tokio::test]
async fn forgotten_text_disappears_from_application_database_and_unpinned_wal() {
    let dir = tempdir().unwrap();
    let db = setup(dir.path()).await;
    let grant = db.begin_memory("a".into()).await.unwrap();
    let mut t = turn("x");
    let marker = "TEMP-SYNTHETIC-UNIQUE-CONTENT-9385";
    t.question.push_str(marker);
    t.answer.push_str(marker);
    db.record_turn(&grant, t).await.unwrap();
    db.drain_learning("a".into(), 8).await.unwrap();
    db.forget("a".into(), None).await.unwrap();
    for file in fs::read_dir(dir.path()).unwrap() {
        let file = file.unwrap();
        if file.file_name().to_string_lossy().contains("sqlite3") {
            let bytes = fs::read(file.path()).unwrap();
            assert!(!bytes.windows(marker.len()).any(|w| w == marker.as_bytes()));
        }
    }
}

#[tokio::test]
async fn db26_rebuild_uses_events_only_and_matches_online_projection() {
    let dir = tempdir().unwrap();
    let db = setup(dir.path()).await;
    let a = db.begin_memory("a".into()).await.unwrap();
    let b = db.begin_memory("b".into()).await.unwrap();
    for (grant, id) in [(&a, "t1"), (&a, "t2"), (&b, "t1")] {
        db.record_turn(grant, turn(id)).await.unwrap();
    }
    for student in ["a", "b"] {
        db.drain_learning(student.into(), 8).await.unwrap();
    }
    let before = db.evidence("a".into()).await.unwrap();
    let other = db.evidence("b".into()).await.unwrap();
    db.shutdown().await.unwrap();
    let raw = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    raw.execute("DELETE FROM learning_evidence WHERE record_id IN (SELECT id FROM learning_sources WHERE student_id='a')",[]).unwrap();
    drop(raw);
    let db = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(db.evidence("a".into()).await, Err(StoreError::Corrupt));
    assert_eq!(db.rebuild("a".into()).await.unwrap(), 2);
    let after = db.evidence("a".into()).await.unwrap();
    assert_eq!(after, before);
    assert_eq!(project(&before), project(&after));
    assert_eq!(db.evidence("b".into()).await.unwrap(), other);
}

#[tokio::test]
async fn abrupt_exit_after_source_commit_recovers_the_job_and_revokes_recording() {
    const CHILD: &str = "WXT_TEST_PENDING_LEARNING";
    if let Some(path) = std::env::var_os(CHILD) {
        let db = setup(Path::new(&path)).await;
        let grant = db.begin_memory("a".into()).await.unwrap();
        db.record_turn(&grant, turn("committed")).await.unwrap();
        std::process::exit(17);
    }
    let dir = tempdir().unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "abrupt_exit_after_source_commit_recovers_the_job_and_revokes_recording",
        ])
        .env(CHILD, dir.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(17));
    let db = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(db.count_records("a".into()).await.unwrap(), 1);
    assert_eq!(db.drain_learning("a".into(), 8).await.unwrap(), 1);
    assert_eq!(db.drain_learning("a".into(), 8).await.unwrap(), 0);
    assert!(!db.evidence("a".into()).await.unwrap().is_empty());
    let raw = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    assert_eq!(
        raw.query_row(
            "SELECT active FROM memory_permissions WHERE student_id='a'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
}

#[tokio::test]
async fn a_future_extractor_is_never_replaced_by_an_older_client() {
    let dir = tempdir().unwrap();
    let db = setup(dir.path()).await;
    let grant = db.begin_memory("a".into()).await.unwrap();
    db.record_turn(&grant, turn("once")).await.unwrap();
    db.drain_learning("a".into(), 8).await.unwrap();
    db.shutdown().await.unwrap();
    let raw = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    raw.execute("UPDATE learning_events SET extractor=999", [])
        .unwrap();
    drop(raw);
    assert!(matches!(
        SqliteStore::open(dir.path()),
        Err(StoreError::Incompatible)
    ));
    let raw = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    let version: i64 = raw
        .query_row("SELECT extractor FROM learning_events", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, 999);
    assert_eq!(
        raw.query_row("SELECT count(*) FROM learning_jobs", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn malformed_projection_cannot_change_evidence_attribution() {
    let dir = tempdir().unwrap();
    let db = setup(dir.path()).await;
    let grant = db.begin_memory("a".into()).await.unwrap();
    db.record_turn(&grant, turn("once")).await.unwrap();
    db.drain_learning("a".into(), 8).await.unwrap();
    let expected = db.evidence("a".into()).await.unwrap();
    db.shutdown().await.unwrap();

    for sql in [
        "UPDATE learning_evidence SET object_key='other-'||object_key",
        "UPDATE learning_evidence SET payload=replace(payload,'Displayed','Independent') WHERE role='teacher'",
    ] {
        let raw = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
        assert!(raw.execute(sql, []).unwrap() > 0);
        drop(raw);
        let db = SqliteStore::open(dir.path()).unwrap();
        assert_eq!(db.evidence("a".into()).await, Err(StoreError::Corrupt));
        assert_eq!(db.rebuild("a".into()).await.unwrap(), 1);
        assert_eq!(db.evidence("a".into()).await.unwrap(), expected);
        db.shutdown().await.unwrap();
    }
}

#[tokio::test]
async fn stale_replacement_cannot_revive_superseded_text_or_its_evidence() {
    let dir = tempdir().unwrap();
    let db = setup(dir.path()).await;
    let grant = db.begin_memory("a".into()).await.unwrap();
    let id = db.record_turn(&grant, turn("student-edit")).await.unwrap();
    let first = || Correction::Replace("月相和月球有什么关系？".into());
    let latest = || Correction::Replace("小水珠来自水蒸气的凝结。".into());
    db.correct("a".into(), id, 1, first()).await.unwrap();
    db.correct("a".into(), id, 1, first()).await.unwrap();
    db.correct("a".into(), id, 2, latest()).await.unwrap();
    db.drain_learning("a".into(), 8).await.unwrap();
    let expected = db.record("a".into(), id).await.unwrap();
    let evidence = db.evidence("a".into()).await.unwrap();
    assert_eq!(expected.revision, 3);
    assert!(evidence.iter().any(|(_, e)| e.key == "condensation"));
    assert_eq!(
        db.correct("a".into(), id, 1, first()).await,
        Err(StoreError::Conflict)
    );
    assert_eq!(
        db.correct("a".into(), id, 2, Correction::Quoted).await,
        Err(StoreError::Conflict)
    );
    assert_eq!(
        db.correct("a".into(), id, 4, first()).await,
        Err(StoreError::Conflict)
    );
    db.correct("a".into(), id, 2, latest()).await.unwrap();
    assert_eq!(db.record("a".into(), id).await.unwrap(), expected);
    assert_eq!(db.drain_learning("a".into(), 8).await.unwrap(), 0);
    assert_eq!(db.evidence("a".into()).await.unwrap(), evidence);

    let (x, y) = tokio::join!(
        db.correct(
            "a".into(),
            id,
            3,
            Correction::Replace("光源为何能发光？".into())
        ),
        db.correct(
            "a".into(),
            id,
            3,
            Correction::Replace("诗歌有什么意象？".into())
        )
    );
    assert!(matches!(
        (x, y),
        (Ok(()), Err(StoreError::Conflict)) | (Err(StoreError::Conflict), Ok(()))
    ));
    assert_eq!(db.record("a".into(), id).await.unwrap().revision, 4);
    assert_eq!(db.drain_learning("a".into(), 8).await.unwrap(), 1);
}

#[tokio::test]
async fn history_review_pages_do_not_reuse_a_cached_approval_after_correction() {
    let dir = tempdir().unwrap();
    let db = setup(dir.path()).await;
    let grant = db.begin_memory("a".into()).await.unwrap();
    for i in 1..=129 {
        let mut row = turn(&format!("test-{i}"));
        if i == 65 {
            row.answer = "月光能照出影子。请提供你的电话。".into();
        }
        db.record_turn(&grant, row).await.unwrap();
    }
    for count in [64, 64, 1, 0] {
        assert_eq!(db.drain_learning("a".into(), 64).await.unwrap(), count);
    }
    let first = db.evidence("a".into()).await.unwrap();
    assert!(first.iter().all(|(id, _)| *id != 65));
    assert!(first.iter().any(|(id, _)| *id == 129));
    assert_eq!(db.evidence("a".into()).await.unwrap(), first);
    let replacement = "月亮为什么能照出影子？我想单人前往河岸看水流，帮我安排路线。";
    db.correct("a".into(), 129, 1, Correction::Replace(replacement.into()))
        .await
        .unwrap();
    assert_eq!(db.drain_learning("a".into(), 1).await.unwrap(), 1);
    assert!(!db.record("a".into(), 129).await.unwrap().displayable());
    let refreshed = db.evidence("a".into()).await.unwrap();
    assert!(refreshed.iter().all(|(id, _)| *id != 65 && *id != 129));
    assert!(refreshed.iter().any(|(id, _)| *id == 128));
}

#[tokio::test]
async fn accepted_turn_identifiers_must_remain_portable_and_versions_must_be_unambiguous() {
    let dir = tempdir().unwrap();
    let db = setup(dir.path()).await;
    let grant = db.begin_memory("a".into()).await.unwrap();
    let mut invalid = turn("invalid");
    invalid.branch = "bad branch".into();
    assert_eq!(
        db.record_turn(&grant, invalid).await,
        Err(StoreError::Invalid)
    );
    let first = turn("one");
    let id = db.record_turn(&grant, first.clone()).await.unwrap();
    let mut clash = turn("two");
    clash.version.clone_from(&first.version);
    assert_eq!(
        db.record_turn(&grant, clash.clone()).await,
        Err(StoreError::Conflict)
    );
    assert_eq!(db.record_turn(&grant, first).await.unwrap(), id);
    let other = db.begin_memory("b".into()).await.unwrap();
    db.record_turn(&other, clash).await.unwrap();
    db.export_archive("a".into()).await.unwrap();
    db.export_archive("b".into()).await.unwrap();
}

#[tokio::test]
async fn missing_or_stale_extraction_jobs_recover_once_without_restoring_deleted_sources() {
    let dir = tempdir().unwrap();
    let db = setup(dir.path()).await;
    let grant = db.begin_memory("a".into()).await.unwrap();
    let gone = db.record_turn(&grant, turn("gone")).await.unwrap();
    let missing = db.record_turn(&grant, turn("missing")).await.unwrap();
    let outdated = db.record_turn(&grant, turn("outdated")).await.unwrap();
    db.correct("a".into(), outdated, 1, Correction::Quoted)
        .await
        .unwrap();
    db.forget("a".into(), Some(gone)).await.unwrap();
    db.shutdown().await.unwrap();

    let raw = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    raw.execute("DELETE FROM learning_jobs WHERE record_id=?", [missing])
        .unwrap();
    raw.execute(
        "UPDATE learning_jobs SET generation=generation+1, revision=1",
        [],
    )
    .unwrap();
    drop(raw);
    let db = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(db.drain_learning("a".into(), 8).await.unwrap(), 2);
    assert_eq!(db.drain_learning("a".into(), 8).await.unwrap(), 0);
    let evidence = db.evidence("a".into()).await.unwrap();
    assert!(evidence.iter().any(|(id, _)| *id == missing));
    assert!(
        evidence
            .iter()
            .any(|(id, e)| *id == outdated && e.support == Support::Quoted)
    );
    assert!(evidence.iter().all(|(id, _)| *id != gone));
    db.shutdown().await.unwrap();
    let db = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(db.drain_learning("a".into(), 8).await.unwrap(), 0);
    assert_eq!(db.evidence("a".into()).await.unwrap(), evidence);
}

#[tokio::test]
async fn a_quoted_observation_cannot_be_promoted_by_a_structurally_valid_projection() {
    let dir = tempdir().unwrap();
    let db = setup(dir.path()).await;
    let grant = db.begin_memory("a".into()).await.unwrap();
    let id = db.record_turn(&grant, turn("quotation")).await.unwrap();
    db.correct("a".into(), id, 1, Correction::Quoted)
        .await
        .unwrap();
    db.drain_learning("a".into(), 8).await.unwrap();
    let original = db.evidence("a".into()).await.unwrap();
    assert!(original.iter().any(|(_, e)| e.support == Support::Quoted));
    db.shutdown().await.unwrap();

    let raw = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    assert!(raw.execute("UPDATE learning_evidence SET payload=replace(payload,'Quoted','Independent') WHERE role='student'", []).unwrap() > 0);
    drop(raw);
    let db = SqliteStore::open(dir.path()).unwrap();
    assert!(matches!(
        db.evidence("a".into()).await,
        Err(StoreError::Corrupt)
    ));
    assert_eq!(db.rebuild("a".into()).await.unwrap(), 1);
    assert_eq!(db.evidence("a".into()).await.unwrap(), original);
    db.shutdown().await.unwrap();

    let raw = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    raw.execute(
        "UPDATE learning_events SET observations=replace(observations,'Quoted','Independent')",
        [],
    )
    .unwrap();
    drop(raw);
    let db = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(db.rebuild("a".into()).await, Err(StoreError::Corrupt));
    assert!(matches!(
        db.evidence("a".into()).await,
        Err(StoreError::Corrupt)
    ));
}

#[tokio::test]
async fn a_deletion_marker_cannot_coexist_with_a_live_source_during_recovery() {
    let dir = tempdir().unwrap();
    let db = setup(dir.path()).await;
    let grant = db.begin_memory("a".into()).await.unwrap();
    db.record_turn(&grant, turn("shared-key")).await.unwrap();
    db.shutdown().await.unwrap();

    let raw = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    raw.execute("INSERT INTO memory_tombstones VALUES('b','shared-key')", [])
        .unwrap();
    drop(raw);
    // A key collision on a different student's device is independent.
    let db = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(db.count_records("a".into()).await.unwrap(), 1);
    db.shutdown().await.unwrap();

    let path = dir.path().join(DATABASE_FILE);
    let raw = Connection::open(&path).unwrap();
    raw.execute("INSERT INTO memory_tombstones VALUES('a','shared-key')", [])
        .unwrap();
    drop(raw);
    assert!(matches!(
        SqliteStore::open(dir.path()),
        Err(StoreError::Corrupt)
    ));
    let raw = Connection::open(path).unwrap();
    assert_eq!(
        raw.query_row("SELECT count(*) FROM memory_tombstones", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        2
    );
}
