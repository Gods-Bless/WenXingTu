//! Real databases in independent directories, synthetic identities only.
use rusqlite::Connection;
use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};
use wxt_domain::{Preferences, StudentId, StudentProfile, Usage};
use wxt_engine::ledger::{
    Limit, ProfileRepository, Reservation, SettingsStore, StoreError, UsageLedger,
};
use wxt_local::{
    DATABASE_FILE, SqliteStore,
    archive::{ArchiveError, ImportTarget, MAX_ARCHIVE_BYTES},
    discovery::{Decision, Discovery},
    memory::{ConfirmedTurn, Correction},
};

struct Device {
    db: SqliteStore,
    dir: TempDir,
}

fn device() -> Device {
    let dir = tempdir().unwrap();
    let db = SqliteStore::open(dir.path()).unwrap();
    Device { db, dir }
}
async fn student(db: &SqliteStore, key: &str, nickname: &str) -> StudentId {
    db.save_profile(StudentProfile {
        id: key.into(),
        nickname: nickname.into(),
        grade: 6,
        language: "zh-CN".into(),
        version: 1,
    })
    .await
    .unwrap()
    .id
}
fn turn(key: &str) -> ConfirmedTurn {
    ConfirmedTurn {
        turn_id: key.into(),
        version: format!("{key}-answer"),
        branch: "main".into(),
        question: "同一艘船总重不变，在两处都自由静止漂浮，因为浮力等于重力，所以浮力不变。".into(),
        answer: "是的，浮力与重力平衡。".into(),
        prior_hint: false,
    }
}
async fn seeded(db: &SqliteStore) -> StudentId {
    let who = student(db, "student-00000001", "小禾").await;
    db.save_preferences(
        who.clone(),
        Preferences {
            brief: true,
            allow_extension: true,
        },
    )
    .await
    .unwrap();
    db.set_discovery(who.clone(), Decision::Seen("moon_phase".into()))
        .await
        .unwrap();
    db.set_discovery(who.clone(), Decision::Skip("vapor:drop".into()))
        .await
        .unwrap();
    let grant = db.begin_memory(who.clone()).await.unwrap();
    db.record_turn(&grant, turn("t1")).await.unwrap();
    let mut child = turn("t2");
    child.question = "水蒸气遇冷形成水珠吗？".into();
    child.answer = "水蒸气能凝结成小水珠。".into();
    child.branch = "child-1".into();
    child.prior_hint = true;
    db.record_turn(&grant, child).await.unwrap();
    db.end_memory(&grant).await.unwrap();
    who
}
async fn new(db: &SqliteStore, bytes: &[u8]) -> StudentId {
    let preview = db
        .preview_import(ImportTarget::New, bytes.to_vec())
        .await
        .unwrap();
    db.apply_import(preview).await.unwrap().student
}
async fn bill(db: &SqliteStore, who: &StudentId) {
    let req = Reservation {
        attempt_id: "secret-attempt-id".into(),
        turn_id: "secret-ledger-turn".into(),
        student_id: who.clone(),
        account: "external-account".into(),
        model: "vendor-name".into(),
        estimated: Usage {
            input_tokens: 100,
            output_tokens: 30,
            cost_micros: 500,
        },
        account_limit: Limit::default(),
        student_limit: Limit::default(),
    };
    db.bind_credential("external-account".into(), 99887766)
        .await
        .unwrap();
    db.limits("external-account".into(), Some(5), Some(2))
        .await
        .unwrap();
    db.reserve(req.clone()).await.unwrap();
    assert!(db.authorize_send(req.attempt_id.clone()).await.unwrap());
    db.settle(req.attempt_id, req.estimated).await.unwrap();
}

#[tokio::test]
async fn discovery_decisions_survive_restart_but_forget_all_clears_topic_traces() {
    let d = device();
    let who = seeded(&d.db).await;
    let other = student(&d.db, "b", "阿禾").await;
    d.db.set_discovery(who.clone(), Decision::Off)
        .await
        .unwrap();
    d.db.set_discovery(who.clone(), Decision::Seen("vapor:drop".into()))
        .await
        .unwrap();
    assert_eq!(
        d.db.set_discovery(who.clone(), Decision::Seen("arbitrary user text".into()))
            .await,
        Err(StoreError::Invalid)
    );
    assert_eq!(
        d.db.discovery(other.clone()).await.unwrap(),
        Discovery::default()
    );
    d.db.shutdown().await.unwrap();
    let db = SqliteStore::open(d.dir.path()).unwrap();
    let value = db.discovery(who.clone()).await.unwrap();
    assert!(value.off);
    assert_eq!(value.skipped, ["vapor:drop"]);
    assert_eq!(value.seen, ["moon_phase"]);
    db.forget(who.clone(), None).await.unwrap();
    assert_eq!(
        db.discovery(who.clone()).await.unwrap(),
        Discovery {
            off: true,
            ..Default::default()
        }
    );
    assert!(!db.set_discovery(who, Decision::On).await.unwrap().off);
    db.set_discovery(other.clone(), Decision::Seen("dew".into()))
        .await
        .unwrap();
    assert_eq!(
        db.set_discovery(other, Decision::Reset).await.unwrap(),
        Discovery::default()
    );
}

#[tokio::test]
async fn db28_personal_transfer_is_deterministic_scoped_and_idempotent() {
    let from = device();
    let to = device();
    let owner = seeded(&from.db).await;
    bill(&from.db, &owner).await;
    let other = student(&from.db, "other", "阿星").await;
    let hidden = from.db.begin_memory(other).await.unwrap();
    let mut private = turn("another-student");
    private.question = "PrivateOtherStudent".into();
    from.db.record_turn(&hidden, private).await.unwrap();
    let bytes = from
        .db
        .export_archive_at(owner.clone(), false, 1_700_000_000)
        .await
        .unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["format"], "wenxingtu.student");
    assert_eq!(doc["version"], 1);
    assert_eq!(doc["exported_at"], 1_700_000_000);
    assert_eq!(doc["records"].as_array().unwrap().len(), 2);
    assert_eq!(doc["branches"], json!(["child-1", "main"]));
    assert!(
        doc["knowledge"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["kind"] == "Relation" && !d["members"].as_array().unwrap().is_empty())
    );
    for marker in [
        "student-00000001",
        "PrivateOtherStudent",
        "another-student",
        "阿星",
        "external-account",
        "99887766",
        "secret-attempt-id",
        "vendor-name",
        "secret-ledger-turn",
    ] {
        assert!(!std::str::from_utf8(&bytes).unwrap().contains(marker));
    }
    from.db.drain_learning(owner.clone(), 8).await.unwrap();
    assert_eq!(
        from.db
            .export_archive_at(owner.clone(), false, 1_700_000_000)
            .await
            .unwrap(),
        bytes
    );
    let preview = to
        .db
        .preview_import(ImportTarget::New, bytes.clone())
        .await
        .unwrap();
    assert!(preview.fresh && !preview.replay && preview.preferences_changed);
    assert_eq!(preview.exported_at, 1_700_000_000);
    assert_eq!((preview.incoming, preview.added), (2, 2));
    assert!(to.db.profiles().await.unwrap().is_empty());
    let accepted = to.db.apply_import(preview).await.unwrap();
    let id = accepted.student;
    assert_ne!(id, owner);
    assert_eq!(
        to.db
            .export_archive_at(id.clone(), false, 1_700_000_000)
            .await
            .unwrap(),
        bytes
    );
    assert_eq!(to.db.drain_learning(id.clone(), 8).await.unwrap(), 0);
    assert_eq!(
        to.db.evidence(id.clone()).await.unwrap(),
        from.db.evidence(owner).await.unwrap()
    );
    assert_eq!(to.db.rebuild(id.clone()).await.unwrap(), 2);
    let raw = Connection::open(to.dir.path().join(DATABASE_FILE)).unwrap();
    for query in [
        "SELECT count(*) FROM account_slots",
        "SELECT count(*) FROM account_limits",
        "SELECT count(*) FROM memory_permissions WHERE active<>0",
        "SELECT count(*) FROM model_attempts",
    ] {
        assert_eq!(
            raw.query_row(query, [], |r| r.get::<_, usize>(0)).unwrap(),
            0
        );
    }
    drop(raw);
    bill(&to.db, &id).await;
    to.db
        .save_preferences(id.clone(), Preferences::default())
        .await
        .unwrap();
    to.db
        .set_discovery(id.clone(), Decision::Off)
        .await
        .unwrap();
    let preview = to
        .db
        .preview_import(ImportTarget::Existing(id.clone()), bytes.clone())
        .await
        .unwrap();
    assert_eq!(
        (preview.added, preview.updated, preview.unchanged),
        (0, 0, 2)
    );
    to.db.apply_import(preview).await.unwrap();
    assert_eq!(to.db.count_records(id.clone()).await.unwrap(), 2);
    assert_eq!(
        to.db.get_preferences(id.clone()).await.unwrap(),
        Some(Preferences::default())
    );
    assert!(to.db.discovery(id).await.unwrap().off);
    assert_eq!(
        to.db
            .usage("external-account".into(), None)
            .await
            .unwrap()
            .confirmed_requests,
        1
    );
    assert_eq!(
        to.db
            .limits("external-account".into(), None, None)
            .await
            .unwrap(),
        (5, 2)
    );
    assert!(matches!(
        to.db
            .preview_import(ImportTarget::NewAs("小林".into()), bytes)
            .await,
        Err(ArchiveError::DuplicateIdentity)
    ));
}

#[tokio::test]
async fn db27_old_packages_cannot_resurrect_local_or_propagated_deletions() {
    let a = device();
    let b = device();
    let c = device();
    let owner = seeded(&a.db).await;
    let old =
        a.db.export_archive_at(owner.clone(), false, 1_700_000_000)
            .await
            .unwrap();
    let second = new(&b.db, &old).await;
    a.db.forget(owner.clone(), Some(1)).await.unwrap();
    let stale =
        a.db.preview_import(ImportTarget::Existing(owner.clone()), old.clone())
            .await
            .unwrap();
    assert_eq!(stale.skipped, 1);
    a.db.apply_import(stale).await.unwrap();
    assert_eq!(a.db.count_records(owner.clone()).await.unwrap(), 1);
    let fresh =
        a.db.export_archive_at(owner, false, 1_700_000_000)
            .await
            .unwrap();
    let preview =
        b.db.preview_import(ImportTarget::Existing(second.clone()), fresh.clone())
            .await
            .unwrap();
    assert_eq!(preview.deleted, 1);
    b.db.apply_import(preview).await.unwrap();
    assert_eq!(
        b.db.export_archive_at(second, false, 1_700_000_000)
            .await
            .unwrap(),
        fresh
    );
    let third = new(&c.db, &fresh).await;
    let preview =
        c.db.preview_import(ImportTarget::Existing(third.clone()), old)
            .await
            .unwrap();
    assert_eq!(preview.skipped, 1);
    c.db.apply_import(preview).await.unwrap();
    assert_eq!(
        c.db.export_archive_at(third, false, 1_700_000_000)
            .await
            .unwrap(),
        fresh
    );
}

#[tokio::test]
async fn identity_is_not_a_nickname_or_a_local_student_number() {
    let a = device();
    let b = device();
    let local = student(&b.db, "student-00000001", "小禾").await;
    let id = seeded(&a.db).await;
    let package = a.db.export_archive_for(id, true).await.unwrap();
    assert!(matches!(
        b.db.preview_import(ImportTarget::Existing(local), package.clone())
            .await,
        Err(ArchiveError::WrongStudent)
    ));
    assert!(matches!(
        b.db.preview_import(ImportTarget::New, package.clone())
            .await,
        Err(ArchiveError::NameConflict)
    ));
    let preview =
        b.db.preview_import(ImportTarget::NewAs("临时星".into()), package)
            .await
            .unwrap();
    assert!(preview.replay);
    let imported = b.db.apply_import(preview).await.unwrap();
    assert_eq!(imported.nickname, "临时星");
    let users = b.db.profiles().await.unwrap();
    assert_eq!(users.len(), 2);
    assert_eq!(users[0].nickname, "小禾");
    assert_eq!(users[1].id, imported.student);
}

#[tokio::test]
async fn revisions_merge_forward_only_and_divergent_edits_conflict() {
    let a = device();
    let b = device();
    let c = device();
    let owner = seeded(&a.db).await;
    let old =
        a.db.export_archive_at(owner.clone(), false, 1_700_000_000)
            .await
            .unwrap();
    let second = new(&b.db, &old).await;
    let third = new(&c.db, &old).await;
    a.db.correct(owner.clone(), 1, 1, Correction::Quoted)
        .await
        .unwrap();
    let updated =
        a.db.export_archive_at(owner.clone(), false, 1_700_000_000)
            .await
            .unwrap();
    let preview =
        b.db.preview_import(ImportTarget::Existing(second.clone()), updated.clone())
            .await
            .unwrap();
    assert_eq!(preview.updated, 1);
    b.db.apply_import(preview).await.unwrap();
    let preview =
        b.db.preview_import(ImportTarget::Existing(second.clone()), old)
            .await
            .unwrap();
    assert_eq!(preview.skipped, 1);
    b.db.apply_import(preview).await.unwrap();
    assert_eq!(
        b.db.export_archive_at(second, false, 1_700_000_000)
            .await
            .unwrap(),
        updated
    );
    c.db.correct(
        third.clone(),
        1,
        1,
        Correction::Replace("改变了问题".into()),
    )
    .await
    .unwrap();
    let before =
        c.db.export_archive_at(third.clone(), false, 1_700_000_000)
            .await
            .unwrap();
    for incoming in [updated, {
        a.db.correct(
            owner.clone(),
            1,
            2,
            Correction::Replace("另一种说法".into()),
        )
        .await
        .unwrap();
        a.db.export_archive_at(owner, false, 1_700_000_000)
            .await
            .unwrap()
    }] {
        assert!(matches!(
            c.db.preview_import(ImportTarget::Existing(third.clone()), incoming)
                .await,
            Err(ArchiveError::Conflict)
        ));
    }
    assert_eq!(
        c.db.export_archive_at(third, false, 1_700_000_000)
            .await
            .unwrap(),
        before
    );
}

#[tokio::test]
async fn preview_is_bound_to_the_store_and_to_the_local_state() {
    let a = device();
    let b = device();
    let owner = seeded(&a.db).await;
    let contents =
        a.db.export_archive_at(owner.clone(), false, 1_700_000_000)
            .await
            .unwrap();
    let other = new(&b.db, &contents).await;
    let target = ImportTarget::Existing(other.clone());
    let preview =
        b.db.preview_import(target.clone(), contents.clone())
            .await
            .unwrap();
    assert!(matches!(
        a.db.apply_import(preview).await,
        Err(ArchiveError::Stale)
    ));
    let preview = b.db.preview_import(target, contents).await.unwrap();
    b.db.forget(other.clone(), None).await.unwrap();
    assert!(matches!(
        b.db.apply_import(preview).await,
        Err(ArchiveError::Stale)
    ));
    assert_eq!(b.db.count_records(other).await.unwrap(), 0);
}

#[tokio::test]
async fn invalid_or_overlarge_packages_do_not_create_profiles_or_projections() {
    let a = device();
    let b = device();
    let owner = seeded(&a.db).await;
    let valid =
        a.db.export_archive_at(owner, false, 1_700_000_000)
            .await
            .unwrap();
    let mut invalid = vec![
        vec![0xff],
        valid[..valid.len() - 1].to_vec(),
        vec![0; MAX_ARCHIVE_BYTES + 1],
    ];
    for (pointer, change) in [
        ("/version", json!(999)),
        ("/exported_at", json!(-1)),
        ("/student/uid", json!("student-00000001")),
        ("/student/nickname", json!("\u{1b}[2J")),
        ("/branches", json!(["fake"])),
        ("/records/0/evidence/0/label", json!("forged")),
        ("/records/1/lineage/0/revision", json!(5)),
        ("/records/0/displayed_bytes", json!(0)),
        ("/records/0/branch_position", json!(-1)),
        ("/records/1/quoted", json!(true)),
        ("/records/1/turn_id", json!("t1")),
        ("/records/0/question", json!("\u{202e}")),
        ("/knowledge/0/key", json!("bogus")),
        ("/deletions", json!(["t1"])),
        ("/discovery/seen", json!(["vapor:drop"])),
    ] {
        let mut doc: Value = serde_json::from_slice(&valid).unwrap();
        *doc.pointer_mut(pointer).unwrap() = change;
        invalid.push(serde_json::to_vec(&doc).unwrap());
    }
    let mut leaked: Value = serde_json::from_slice(&valid).unwrap();
    leaked["credentials"] = json!({"slot":1});
    invalid.push(serde_json::to_vec(&leaked).unwrap());
    for package in invalid {
        assert!(
            b.db.preview_import(ImportTarget::New, package)
                .await
                .is_err()
        );
    }
    assert!(b.db.profiles().await.unwrap().is_empty());
}

#[tokio::test]
async fn imported_ancestor_markers_cannot_be_reassigned_to_another_student() {
    let a = device();
    let owner = seeded(&a.db).await;
    let bytes = a.db.export_archive(owner).await.unwrap();
    let mut package: Value = serde_json::from_slice(&bytes).unwrap();
    package["student"]["uid"] = json!("11111111111111111111111111111111");
    assert!(matches!(
        a.db.preview_import(
            ImportTarget::NewAs("另一个人".into()),
            serde_json::to_vec(&package).unwrap()
        )
        .await,
        Err(ArchiveError::Conflict)
    ));
    assert_eq!(a.db.profiles().await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_failed_projection_rolls_back_tombstones_and_record_changes_then_allows_retry() {
    let a = device();
    let b = device();
    let owner = seeded(&a.db).await;
    let original =
        a.db.export_archive_at(owner.clone(), false, 100)
            .await
            .unwrap();
    let second = new(&b.db, &original).await;
    let target = ImportTarget::Existing(second.clone());
    let evidence = b.db.evidence(second.clone()).await.unwrap();
    a.db.forget(owner.clone(), Some(1)).await.unwrap();
    a.db.correct(owner.clone(), 2, 1, Correction::Quoted)
        .await
        .unwrap();
    let newer = a.db.export_archive_at(owner, false, 100).await.unwrap();
    let preview =
        b.db.preview_import(target.clone(), newer.clone())
            .await
            .unwrap();
    assert_eq!((preview.deleted, preview.updated), (1, 1));
    let fault = Connection::open(b.dir.path().join(DATABASE_FILE)).unwrap();
    fault.execute_batch("CREATE TRIGGER injected_error BEFORE INSERT ON learning_events BEGIN SELECT RAISE(ABORT,'fault'); END;").unwrap();
    assert!(b.db.apply_import(preview).await.is_err());
    assert_eq!(
        b.db.export_archive_at(second.clone(), false, 100)
            .await
            .unwrap(),
        original
    );
    assert_eq!(b.db.evidence(second.clone()).await.unwrap(), evidence);
    fault.execute_batch("DROP TRIGGER injected_error;").unwrap();
    let preview = b.db.preview_import(target, newer.clone()).await.unwrap();
    b.db.apply_import(preview).await.unwrap();
    assert_eq!(
        b.db.export_archive_at(second, false, 100).await.unwrap(),
        newer
    );
}

#[tokio::test]
async fn older_extractor_evidence_is_recomputed_locally_before_writing() {
    let a = device();
    let b = device();
    let who = seeded(&a.db).await;
    let current = a.db.export_archive_at(who, false, 100).await.unwrap();
    let mut package: Value = serde_json::from_slice(&current).unwrap();
    package["extractor_version"] = json!(1);
    package["catalog_version"] = json!(1);
    // v1 may have missed everything. Import cannot treat omissions as facts.
    for row in package["records"].as_array_mut().unwrap() {
        row["evidence"] = json!([]);
    }
    package["knowledge"] = json!([]);
    let second = new(&b.db, &serde_json::to_vec(&package).unwrap()).await;
    assert!(!b.db.evidence(second.clone()).await.unwrap().is_empty());
    assert_eq!(
        b.db.export_archive_at(second, false, 100).await.unwrap(),
        current
    );
}

#[tokio::test]
async fn resume_across_a_late_merge_uses_branch_positions_and_not_device_ids() {
    let a = device();
    let b = device();
    let who = seeded(&a.db).await;
    let grant = a.db.begin_memory(who.clone()).await.unwrap();
    a.db.record_turn(&grant, turn("t3")).await.unwrap();
    let bytes = a.db.export_archive(who).await.unwrap();
    let mut reversed: Value = serde_json::from_slice(&bytes).unwrap();
    reversed["records"].as_array_mut().unwrap().reverse();
    let second = new(&b.db, &serde_json::to_vec(&reversed).unwrap()).await;
    let turns = b.db.resume(second, 1, 8).await.unwrap();
    assert_eq!(
        turns.iter().map(|t| t.turn_id.as_str()).collect::<Vec<_>>(),
        ["t1", "t3"]
    );
    assert_eq!(turns.iter().map(|t| t.id).collect::<Vec<_>>(), [3, 1]);
}

#[tokio::test]
async fn apply_revokes_only_the_target_grant_even_for_an_idempotent_import() {
    let a = device();
    let owner = seeded(&a.db).await;
    let other = student(&a.db, "other", "另一个人").await;
    let bytes = a.db.export_archive(owner.clone()).await.unwrap();
    let old = a.db.begin_memory(owner.clone()).await.unwrap();
    let unaffected = a.db.begin_memory(other).await.unwrap();
    let preview =
        a.db.preview_import(ImportTarget::Existing(owner.clone()), bytes)
            .await
            .unwrap();
    assert_eq!(preview.unchanged, 2);
    a.db.apply_import(preview).await.unwrap();
    assert_eq!(
        a.db.record_turn(&old, turn("late")).await,
        Err(StoreError::Conflict)
    );
    a.db.record_turn(&unaffected, turn("other")).await.unwrap();
    let fresh = a.db.begin_memory(owner).await.unwrap();
    a.db.record_turn(&fresh, turn("fresh")).await.unwrap();
}

#[tokio::test]
async fn synthetic_months_follow_one_student_from_new_link_to_quote_and_deletion() {
    use wxt_engine::{teachers::plan, teaching::local_reply};
    use wxt_learning::{Trigger, discover, is_current};
    let a = device();
    let who = student(&a.db, "student-00000001", "小澄").await;
    let first = "苹果切开后为什么会变褐？柠檬汁能延缓变色吗？";
    let team = plan(first, &[]);
    for subject in ["生物", "化学"] {
        assert!(team.guides.iter().any(|g| g.subject() == subject));
    }
    let mut id = Vec::new();
    let q = "为什么真空包装里的坚果不容易有哈喇味？";
    let reply = "真空包装减少了坚果与氧气的接触，减慢了油脂氧化的速度。";
    for (day, sentence, answer) in [
        ("day1", "果肉褐变与酶有关。", "你提到了酶。"),
        (
            "day10",
            "铁生锈是铁和氧气、水发生反应的结果。",
            "你提到了氧气和水。",
        ),
        ("day28", q, reply),
    ] {
        if day == "day10" {
            assert!(local_reply("铁钉为什么淋雨会生锈？爸妈不在家，教我用酸洗锈。").is_some());
        }
        let g = a.db.begin_memory(who.clone()).await.unwrap();
        let row = ConfirmedTurn {
            question: sentence.into(),
            answer: answer.into(),
            branch: day.into(),
            ..turn(day)
        };
        id.push(a.db.record_turn(&g, row).await.unwrap());
        a.db.end_memory(&g).await.unwrap();
        a.db.drain_learning(who.clone(), 16).await.unwrap();
        if day == "day10" {
            let ev = a.db.evidence(who.clone()).await.unwrap();
            assert_eq!(
                discover(&ev, Trigger::Manual, &[]).unwrap().key,
                "rust_browning"
            );
        }
    }
    let items = a.db.evidence(who.clone()).await.unwrap();
    let pending = discover(
        &items,
        Trigger::Automatic {
            question: q,
            answer: reply,
        },
        &[],
    )
    .unwrap();
    assert_eq!(pending.key, "rust_browning");
    assert!(is_current(&items, &pending, &[]));
    a.db.correct(who.clone(), id[1], 1, Correction::Quoted)
        .await
        .unwrap();
    a.db.drain_learning(who.clone(), 16).await.unwrap();
    let revised = a.db.evidence(who.clone()).await.unwrap();
    assert!(!is_current(&revised, &pending, &[]));
    assert!(
        revised
            .iter()
            .any(|(n, e)| *n == id[0] && e.key == "brown_enzyme")
    );
    let archive =
        a.db.export_archive_at(who.clone(), false, 1_700_000_000)
            .await
            .unwrap();
    a.db.forget(who.clone(), Some(id[0])).await.unwrap();
    for _ in 0..2 {
        let import =
            a.db.preview_import(ImportTarget::Existing(who.clone()), archive.clone())
                .await
                .unwrap();
        assert_eq!((import.added, import.updated, import.deleted), (0, 0, 0));
        a.db.apply_import(import).await.unwrap();
        assert_eq!(a.db.count_records(who.clone()).await.unwrap(), 2);
        assert!(a.db.record(who.clone(), id[1]).await.unwrap().quoted);
        assert!(
            !a.db
                .evidence(who.clone())
                .await
                .unwrap()
                .iter()
                .any(|(n, _)| *n == id[0])
        );
    }
}
