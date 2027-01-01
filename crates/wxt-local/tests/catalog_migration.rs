//! The fixture was exported by wenxingtu 0.1.0 in an empty, offline
//! directory. Only opaque IDs and timestamps were made deterministic.
//! These questions, the learner and the replay answer are all synthetic.
use rusqlite::Connection;
use serde_json::{Value, json};
use tempfile::tempdir;
use wxt_domain::StudentId;
use wxt_learning::{CATALOG_VERSION, EXTRACTOR_VERSION, Source, Support};
use wxt_local::{
    DATABASE_FILE, SqliteStore,
    archive::{ArchiveError, ImportTarget},
    discovery::Decision,
    memory::Correction,
};

const V1: &[u8] = include_bytes!("fixtures/catalog_v1_replay.json");

async fn import_v1(db: &SqliteStore) -> StudentId {
    let preview = db
        .preview_import(ImportTarget::New, V1.to_vec())
        .await
        .unwrap();
    assert!(preview.replay);
    assert_eq!((preview.added, preview.updated, preview.deleted), (4, 0, 0));
    assert!(db.profiles().await.unwrap().is_empty());
    db.apply_import(preview).await.unwrap().student
}

async fn current(db: &SqliteStore, who: &StudentId) -> Vec<u8> {
    db.export_archive_at(who.clone(), true, 1_700_000_000)
        .await
        .unwrap()
}

#[tokio::test]
async fn old_catalog_replays_new_concepts_without_converting_quotes_or_teacher_text() {
    let dir = tempdir().unwrap();
    let db = SqliteStore::open(dir.path()).unwrap();
    let who = import_v1(&db).await;
    assert_eq!(
        db.discovery(who.clone()).await.unwrap().skipped,
        ["ship_waterline"]
    );
    let observations = db.evidence(who.clone()).await.unwrap();
    assert!(
        observations
            .iter()
            .all(|(_, item)| item.catalog_version == CATALOG_VERSION
                && item.extractor_version == EXTRACTOR_VERSION)
    );
    assert!(observations.iter().any(|(id, item)| *id == 3
        && item.key == "sun_colors"
        && item.source == Source::Student
        && item.support == Support::Independent));
    assert!(observations.iter().any(|(id, item)| *id == 4
        && item.key == "blue_scatter"
        && item.source == Source::Student
        && item.support == Support::Quoted));
    assert!(
        observations
            .iter()
            .all(|(id, item)| if item.source == Source::Teacher {
                item.support == Support::Displayed
            } else {
                *id != 4 || item.support == Support::Quoted
            })
    );
    let bytes = current(&db, &who).await;
    let new: Value = serde_json::from_slice(&bytes).unwrap();
    let old: Value = serde_json::from_slice(V1).unwrap();
    for key in [
        "student",
        "preferences",
        "discovery",
        "branches",
        "deletions",
    ] {
        assert_eq!(new[key], old[key]);
    }
    assert_eq!(new["version"], old["version"]);
    assert_eq!(new["catalog_version"], CATALOG_VERSION);
    assert_eq!(new["extractor_version"], EXTRACTOR_VERSION);
    for (i, row) in old["records"].as_array().unwrap().iter().enumerate() {
        for (key, value) in row.as_object().unwrap() {
            if key != "evidence" {
                assert_eq!(&new["records"][i][key], value);
            }
        }
    }
    // A new export can be read from another device without adding a single
    // extra observation. Its immediate current evidence matches the source.
    let other_dir = tempdir().unwrap();
    let other = SqliteStore::open(other_dir.path()).unwrap();
    let preview = other
        .preview_import(ImportTarget::New, bytes.clone())
        .await
        .unwrap();
    let owner = other.apply_import(preview).await.unwrap().student;
    assert_eq!(other.evidence(owner.clone()).await.unwrap(), observations);
    assert_eq!(current(&other, &owner).await, bytes);
    assert_eq!(other.drain_learning(owner, 64).await.unwrap(), 0);
}

#[tokio::test]
async fn legacy_definitions_and_observations_are_checked_before_the_profile_is_created() {
    let dir = tempdir().unwrap();
    let db = SqliteStore::open(dir.path()).unwrap();
    for (path, value, expected) in [
        ("/catalog_version", json!(999), ArchiveError::Unsupported),
        (
            "/extractor_version",
            json!(EXTRACTOR_VERSION),
            ArchiveError::Unsupported,
        ),
        (
            "/catalog_version",
            json!(CATALOG_VERSION),
            ArchiveError::Unsupported,
        ),
        ("/projector_version", json!(999), ArchiveError::Unsupported),
        (
            "/knowledge/0/condition",
            json!("外部说明"),
            ArchiveError::Invalid,
        ),
        (
            "/records/0/evidence/0/support",
            json!("Prompted"),
            ArchiveError::Invalid,
        ),
        ("/records/2/evidence", json!([]), ArchiveError::Invalid),
        (
            "/records/0/question",
            json!("没有提及任何知识点"),
            ArchiveError::Invalid,
        ),
    ] {
        let mut value_v1: Value = serde_json::from_slice(V1).unwrap();
        *value_v1.pointer_mut(path).unwrap() = value;
        let outcome = db
            .preview_import(ImportTarget::New, serde_json::to_vec(&value_v1).unwrap())
            .await;
        assert_eq!(outcome.err(), Some(expected), "{path}");
    }
    assert!(db.profiles().await.unwrap().is_empty());
}

#[tokio::test]
async fn replay_respects_local_deletion_correction_and_discovery_choices() {
    let dir = tempdir().unwrap();
    let db = SqliteStore::open(dir.path()).unwrap();
    let who = import_v1(&db).await;
    db.forget(who.clone(), Some(1)).await.unwrap();
    db.correct(
        who.clone(),
        3,
        1,
        Correction::Replace("玻璃上的水是凝结形成的。".into()),
    )
    .await
    .unwrap();
    db.set_discovery(who.clone(), Decision::Skip("sky_twilight".into()))
        .await
        .unwrap();
    db.set_discovery(who.clone(), Decision::Off).await.unwrap();
    assert_eq!(db.drain_learning(who.clone(), 64).await.unwrap(), 1);
    let expected = current(&db, &who).await;
    let before = db.evidence(who.clone()).await.unwrap();
    assert!(
        before
            .iter()
            .all(|(id, e)| *id != 1 && (*id != 3 || e.source == Source::Student))
    );
    db.shutdown().await.unwrap();
    let db = SqliteStore::open(dir.path()).unwrap();
    for _ in 0..2 {
        let preview = db
            .preview_import(ImportTarget::Existing(who.clone()), V1.to_vec())
            .await
            .unwrap();
        assert_eq!(
            (
                preview.skipped,
                preview.unchanged,
                preview.added,
                preview.updated
            ),
            (2, 2, 0, 0)
        );
        db.apply_import(preview).await.unwrap();
        assert_eq!(db.rebuild(who.clone()).await.unwrap(), 3);
        assert_eq!(db.evidence(who.clone()).await.unwrap(), before);
        assert_eq!(current(&db, &who).await, expected);
    }
}

#[tokio::test]
async fn interrupted_catalog_upgrade_rolls_back_then_resumes_only_outstanding_records() {
    let dir = tempdir().unwrap();
    let db = SqliteStore::open(dir.path()).unwrap();
    let who = import_v1(&db).await;
    let expected = db.evidence(who.clone()).await.unwrap();
    let initial = current(&db, &who).await;
    db.shutdown().await.unwrap();
    // Simulate stale derived rows and fail after work has already started.
    let path = dir.path().join(DATABASE_FILE);
    let raw = Connection::open(&path).unwrap();
    raw.execute_batch(
        "UPDATE learning_events SET catalog=1, extractor=3;
         CREATE TRIGGER fail_upgrade BEFORE DELETE ON learning_events
         WHEN (SELECT COUNT(*) FROM learning_events)=3
         BEGIN SELECT RAISE(ABORT,'synthetic'); END;",
    )
    .unwrap();
    drop(raw);
    assert!(SqliteStore::open(dir.path()).is_err());
    let raw = Connection::open(&path).unwrap();
    for (table, n) in [
        ("learning_events", 4),
        ("learning_jobs", 0),
        ("learning_evidence", expected.len()),
    ] {
        let value: usize = raw
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(value, n);
    }
    raw.execute_batch("DROP TRIGGER fail_upgrade;").unwrap();
    drop(raw);
    let db = SqliteStore::open(dir.path()).unwrap();
    assert!(db.evidence(who.clone()).await.unwrap().is_empty());
    assert_eq!(db.drain_learning(who.clone(), 1).await.unwrap(), 1);
    db.shutdown().await.unwrap();
    let db = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(db.drain_learning(who.clone(), 64).await.unwrap(), 3);
    assert_eq!(db.drain_learning(who.clone(), 64).await.unwrap(), 0);
    assert_eq!(db.evidence(who.clone()).await.unwrap(), expected);
    assert_eq!(current(&db, &who).await, initial);
}

#[tokio::test]
async fn mixed_v1_update_and_insert_assign_rebuilt_observations_by_source() {
    let dir = tempdir().unwrap();
    let db = SqliteStore::open(dir.path()).unwrap();
    let mut older: Value = serde_json::from_slice(V1).unwrap();
    // This device has not yet seen the sun-colors turn. It has the final
    // turn, but before its quoted attribution. Both turns had only teacher
    // observations in the 0.1 catalog, so those observations still match.
    older["branches"].as_array_mut().unwrap().remove(2);
    older["records"].as_array_mut().unwrap().remove(2);
    older["records"][2]["lineage"].as_array_mut().unwrap().pop();
    older["records"][2]["quoted"] = json!(false);
    older["records"][2]["revision"] = json!(1);
    let first = db
        .preview_import(ImportTarget::New, serde_json::to_vec(&older).unwrap())
        .await
        .unwrap();
    let who = db.apply_import(first).await.unwrap().student;
    let next = db
        .preview_import(ImportTarget::Existing(who.clone()), V1.to_vec())
        .await
        .unwrap();
    assert_eq!((next.added, next.updated, next.unchanged), (1, 1, 2));
    db.apply_import(next).await.unwrap();
    assert!(db.record(who.clone(), 3).await.unwrap().quoted);
    assert_eq!(
        db.record(who.clone(), 4).await.unwrap().turn_id,
        "from-v1-3"
    );
    let actual = db.evidence(who.clone()).await.unwrap();
    for id in [3, 4] {
        let record = db.record(who.clone(), id).await.unwrap();
        let mut expected =
            wxt_learning::extract(&record.question, &record.answer, record.prior_hint);
        if record.quoted {
            for item in &mut expected {
                wxt_learning::mark_quoted(item);
            }
        }
        expected.sort_by(|a, b| (&a.key, a.source).cmp(&(&b.key, b.source)));
        assert_eq!(
            actual
                .iter()
                .filter(|(n, _)| *n == id)
                .map(|(_, e)| e)
                .collect::<Vec<_>>(),
            expected.iter().collect::<Vec<_>>()
        );
    }
}

#[tokio::test]
async fn old_text_blocked_today_cannot_support_a_map_or_a_discovery_but_can_be_removed() {
    use wxt_learning::{Trigger, discover};
    // Both additions were absent from the original ontology. A legitimate
    // old rule match can coexist with words that fail today's review.
    let mut old: Value = serde_json::from_slice(V1).unwrap();
    let reply = format!(
        "{}请提供你的电话。",
        old["records"][0]["answer"].as_str().unwrap()
    );
    old["records"][0]["displayed_bytes"] = json!(reply.len());
    old["records"][0]["answer"] = json!(reply);
    old["records"][2]["question"] =
        json!("阳光看上去是白的，里面有很多颜色的光。我想单人前往河岸看水流，帮我安排路线。");
    let dir = tempdir().unwrap();
    let db = SqliteStore::open(dir.path()).unwrap();
    let pending = db
        .preview_import(ImportTarget::New, serde_json::to_vec(&old).unwrap())
        .await
        .unwrap();
    let who = db.apply_import(pending).await.unwrap().student;
    let visible = |id| id == 2 || id == 4;
    for row in db.history(who.clone(), 8).await.unwrap() {
        assert_eq!(row.displayable(), visible(row.id));
    }
    let filtered = db.evidence(who.clone()).await.unwrap();
    assert!(!filtered.is_empty() && filtered.iter().all(|(id, _)| visible(*id)));
    assert!(discover(&filtered, Trigger::Manual, &[]).is_none());
    let transferred = current(&db, &who).await;
    let package: Value = serde_json::from_slice(&transferred).unwrap();
    assert_eq!(package["records"][0]["answer"], old["records"][0]["answer"]);
    assert_eq!(
        package["records"][2]["question"],
        old["records"][2]["question"]
    );
    assert_eq!(db.rebuild(who.clone()).await.unwrap(), 4);
    assert_eq!(db.evidence(who.clone()).await.unwrap(), filtered);
    db.shutdown().await.unwrap();
    let db = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(db.evidence(who.clone()).await.unwrap(), filtered);
    // Replacing an unsafe answer's question removes that answer. The new
    // question must be assessed anew even when a prior rejection was cached.
    let replacement = old["records"][0]["question"].as_str().unwrap().to_owned() + "。";
    db.correct(who.clone(), 1, 1, Correction::Replace(replacement))
        .await
        .unwrap();
    assert_eq!(db.drain_learning(who.clone(), 64).await.unwrap(), 1);
    assert!(db.record(who.clone(), 1).await.unwrap().displayable());
    assert!(
        db.evidence(who.clone())
            .await
            .unwrap()
            .iter()
            .any(|(id, _)| *id == 1)
    );
    assert_eq!(db.forget(who.clone(), Some(3)).await.unwrap(), 1);
    assert!(
        !std::str::from_utf8(&current(&db, &who).await)
            .unwrap()
            .contains("单人前往河岸")
    );
}

#[tokio::test]
async fn catalog_two_is_verified_before_rebuilding_and_preserves_source_ownership() {
    // These replay turns use only shared v2/v3 objects. The words appended below
    // were invisible to the v2 extractor. Keep v2's own observations on the wire.
    let seed = tempdir().unwrap();
    let source = SqliteStore::open(seed.path()).unwrap();
    let owner = import_v1(&source).await;
    let mut old: Value = serde_json::from_slice(&current(&source, &owner).await).unwrap();
    source.shutdown().await.unwrap();
    old["catalog_version"] = json!(2);
    old["extractor_version"] = json!(4);
    old["generator"] = json!("0.2.0");
    for r in old["records"].as_array_mut().unwrap() {
        for item in r["evidence"].as_array_mut().unwrap() {
            item["catalog_version"] = json!(2);
            item["extractor_version"] = json!(4);
        }
    }
    for (index, extra) in [(1, "还学了惯性定律。"), (3, "我还见过热气球。")] {
        let q = old["records"][index]["question"]
            .as_str()
            .unwrap()
            .to_owned()
            + extra;
        old["records"][index]["question"] = json!(q);
    }
    let dir = tempdir().unwrap();
    let db = SqliteStore::open(dir.path()).unwrap();
    let mut wrong = old.clone();
    wrong["records"][0]["evidence"][0]["support"] = json!("Quoted");
    let result = db
        .preview_import(ImportTarget::New, serde_json::to_vec(&wrong).unwrap())
        .await;
    assert_eq!(result.err(), Some(ArchiveError::Invalid));
    assert!(db.profiles().await.unwrap().is_empty());
    let bytes = serde_json::to_vec(&old).unwrap();
    let preview = db
        .preview_import(ImportTarget::New, bytes.clone())
        .await
        .unwrap();
    let who = db.apply_import(preview).await.unwrap().student;
    let expected = db.evidence(who.clone()).await.unwrap();
    assert!(
        expected
            .iter()
            .any(|(id, e)| *id == 2 && e.key == "inertia_law" && e.support == Support::Independent)
    );
    assert!(
        expected
            .iter()
            .any(|(id, e)| *id == 4 && e.key == "hot_air_balloon" && e.support == Support::Quoted)
    );
    let expected_archive = current(&db, &who).await;
    let output: Value = serde_json::from_slice(&expected_archive).unwrap();
    assert_eq!(output["deletions"], old["deletions"]);
    assert_eq!(output["discovery"], old["discovery"]);
    db.shutdown().await.unwrap();

    // Downgrade the derived rows' version only. No version-2 data may be
    // exposed while the authorized sources await re-extraction.
    let raw = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    raw.execute_batch("UPDATE learning_events SET catalog=2, extractor=4;")
        .unwrap();
    drop(raw);
    let db = SqliteStore::open(dir.path()).unwrap();
    assert!(db.evidence(who.clone()).await.unwrap().is_empty());
    assert_eq!(db.drain_learning(who.clone(), 64).await.unwrap(), 4);
    assert_eq!(db.evidence(who.clone()).await.unwrap(), expected);
    assert_eq!(current(&db, &who).await, expected_archive);
    db.forget(who.clone(), Some(2)).await.unwrap();
    let preview = db
        .preview_import(ImportTarget::Existing(who.clone()), bytes)
        .await
        .unwrap();
    assert_eq!((preview.added, preview.updated, preview.deleted), (0, 0, 0));
    db.apply_import(preview).await.unwrap();
    assert!(
        !db.evidence(who.clone())
            .await
            .unwrap()
            .iter()
            .any(|(_, e)| e.key == "inertia_law")
    );
}

#[tokio::test]
async fn extractor_five_quotes_are_verified_then_reclassified_without_rewriting_history() {
    let seed = tempdir().unwrap();
    let source = SqliteStore::open(seed.path()).unwrap();
    let owner = import_v1(&source).await;
    source
        .correct(
            owner.clone(),
            1,
            1,
            Correction::Replace("月相是地球的影子。".into()),
        )
        .await
        .unwrap();
    assert_eq!(source.drain_learning(owner.clone(), 64).await.unwrap(), 1);
    let mut old: Value = serde_json::from_slice(&current(&source, &owner).await).unwrap();
    source.shutdown().await.unwrap();

    // The v5 extractor missed this attribution. Its observations for the
    // reported misconception were identical to a direct claim.
    let q = "你刚才说，月相是地球的影子。";
    old["records"][0]["question"] = json!(q);
    old["extractor_version"] = json!(5);
    for r in old["records"].as_array_mut().unwrap() {
        for item in r["evidence"].as_array_mut().unwrap() {
            item["extractor_version"] = json!(5);
        }
    }
    let first = old["records"][0]["evidence"].as_array().unwrap();
    assert!(first.iter().any(|e| e["key"] == "moon_phase"
        && e["support"] == "Independent"
        && e["conclusion"] == "Conflicting"));
    let dir = tempdir().unwrap();
    let db = SqliteStore::open(dir.path()).unwrap();
    let mut wrong = old.clone();
    wrong["records"][0]["evidence"][0]["support"] = json!("Quoted");
    assert_eq!(
        db.preview_import(ImportTarget::New, serde_json::to_vec(&wrong).unwrap())
            .await
            .err(),
        Some(ArchiveError::Invalid)
    );
    assert!(db.profiles().await.unwrap().is_empty());

    let bytes = serde_json::to_vec(&old).unwrap();
    let pending = db
        .preview_import(ImportTarget::New, bytes.clone())
        .await
        .unwrap();
    let who = db.apply_import(pending).await.unwrap().student;
    let expected = db.evidence(who.clone()).await.unwrap();
    assert!(
        expected
            .iter()
            .any(|(id, e)| *id == 1 && e.key == "moon_phase" && e.support == Support::Quoted)
    );
    let archive = current(&db, &who).await;
    let output: Value = serde_json::from_slice(&archive).unwrap();
    assert_eq!(output["extractor_version"], json!(EXTRACTOR_VERSION));
    for field in ["question", "quoted", "revision", "lineage", "prior_hint"] {
        assert_eq!(output["records"][0][field], old["records"][0][field]);
    }
    db.shutdown().await.unwrap();

    let raw = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    raw.execute_batch("UPDATE learning_events SET extractor=5;")
        .unwrap();
    drop(raw);
    let db = SqliteStore::open(dir.path()).unwrap();
    assert!(db.evidence(who.clone()).await.unwrap().is_empty());
    assert_eq!(db.drain_learning(who.clone(), 64).await.unwrap(), 4);
    assert_eq!(db.evidence(who.clone()).await.unwrap(), expected);
    assert_eq!(db.rebuild(who.clone()).await.unwrap(), 4);
    assert_eq!(current(&db, &who).await, archive);
    assert_eq!(db.forget(who.clone(), Some(1)).await.unwrap(), 1);
    let again = db
        .preview_import(ImportTarget::Existing(who.clone()), bytes)
        .await
        .unwrap();
    assert_eq!((again.added, again.updated, again.deleted), (0, 0, 0));
    db.apply_import(again).await.unwrap();
    assert!(
        !db.evidence(who.clone())
            .await
            .unwrap()
            .iter()
            .any(|(id, _)| *id == 1)
    );
    assert!(
        !std::str::from_utf8(&current(&db, &who).await)
            .unwrap()
            .contains(q)
    );
}
