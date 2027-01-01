use rusqlite::{Connection, OpenFlags};
use std::{env, fs, path::Path, process::Command};
use tempfile::tempdir;
use wxt_domain::{Preferences, StudentProfile, Usage};
use wxt_engine::ledger::{
    AttemptState, Limit, ProfileRepository, Reservation, SettingsStore, StoreError, UsageLedger,
};
use wxt_local::{DATABASE_FILE, SqliteStore};

#[cfg(unix)]
#[test]
fn reject_redirected_database_lock_and_recovery_files() {
    use std::os::unix::fs::symlink;
    let base = tempdir().unwrap();
    let other = tempdir().unwrap();
    let link = base.path().join("redirect");
    symlink(other.path(), &link).unwrap();
    assert!(SqliteStore::open(&link).is_err());
    assert_eq!(other.path().read_dir().unwrap().count(), 0);
    let untouched = other.path().join("unrelated");
    fs::write(&untouched, "untouched").unwrap();
    for name in [
        DATABASE_FILE,
        "writer.lock",
        "wenxingtu.sqlite3-wal",
        "wenxingtu.sqlite3-shm",
        "wenxingtu.sqlite3-journal",
    ] {
        let dir = tempdir().unwrap();
        symlink(&untouched, dir.path().join(name)).unwrap();
        assert!(SqliteStore::open(dir.path()).is_err());
        assert_eq!(fs::read_to_string(&untouched).unwrap(), "untouched");
    }
}

fn create_private_fixture(path: &Path) {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).unwrap();
}

fn student(id: &str) -> StudentProfile {
    StudentProfile {
        id: id.into(),
        nickname: "小禾".into(),
        grade: 6,
        language: "zh-CN".into(),
        version: 1,
    }
}

fn request(id: &str, who: &str) -> Reservation {
    Reservation {
        attempt_id: id.into(),
        turn_id: "turn".into(),
        student_id: who.into(),
        account: "home".into(),
        model: "offline".into(),
        estimated: Usage {
            input_tokens: 10,
            output_tokens: 10,
            cost_micros: 60,
        },
        account_limit: Limit {
            max_cost_micros: 100,
            ..Limit::default()
        },
        student_limit: Limit::default(),
    }
}

#[tokio::test]
async fn db01_db02_initialize_and_reopen_settings() {
    eprintln!("SQLite runtime {}", rusqlite::version());
    assert!(rusqlite::version_number() >= 3_051_003);
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(dir.path()).unwrap();
    let mut p = student("A");
    assert_eq!(
        store.reserve(request("absent", "A")).await,
        Err(StoreError::NotFound)
    );
    assert_eq!(store.save_profile(p.clone()).await.unwrap(), p);
    assert_eq!(store.save_profile(p.clone()).await.unwrap(), p);
    p.grade = 7;
    assert_eq!(
        store.save_profile(p.clone()).await,
        Err(StoreError::Conflict)
    );
    p.version = 2;
    store.save_profile(p.clone()).await.unwrap();
    store.save_profile(student("B")).await.unwrap();
    let pref = Preferences {
        brief: true,
        allow_extension: false,
    };
    store.save_preferences(p.id.clone(), pref).await.unwrap();
    store.bind_credential("home".into(), 42).await.unwrap();
    store.shutdown().await.unwrap();

    let next = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(next.get_profile("A".into()).await.unwrap(), Some(p));
    assert_eq!(next.get_preferences("A".into()).await.unwrap(), Some(pref));
    assert_eq!(next.get_preferences("B".into()).await.unwrap(), None);
    assert_eq!(next.credential_slot("home".into()).await.unwrap(), Some(42));
    let db = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM schema_migrations", [], |r| r
            .get::<_, u32>(0))
            .unwrap(),
        5
    );
    assert_eq!(
        db.query_row("PRAGMA journal_mode", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "wal"
    );
}

#[tokio::test]
async fn db04_student_and_shared_reservations_are_atomic() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(dir.path()).unwrap();
    for id in ["A", "B"] {
        store.save_profile(student(id)).await.unwrap();
    }
    let (a, b) = tokio::join!(
        store.reserve(request("aa", "A")),
        store.reserve(request("bb", "B"))
    );
    assert!(matches!(
        (&a, &b),
        (Ok(_), Err(StoreError::BudgetExceeded)) | (Err(StoreError::BudgetExceeded), Ok(_))
    ));
    let winning = a.or(b).unwrap().reservation;
    let mut next = winning.clone();
    next.attempt_id = "zz".into();
    next.estimated.cost_micros = 40;
    next.student_limit.max_tokens = 39;
    assert_eq!(
        store.reserve(next.clone()).await,
        Err(StoreError::BudgetExceeded)
    );
    next.student_limit.max_tokens = 40;
    next.student_limit.max_requests = 1;
    assert_eq!(
        store.reserve(next.clone()).await,
        Err(StoreError::BudgetExceeded)
    );
    next.student_limit.max_requests = 2;
    store.reserve(next).await.unwrap();
}

#[tokio::test]
async fn db05_db06_reservation_replay_does_not_repeat_send_permission() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(dir.path()).unwrap();
    store.save_profile(student("A")).await.unwrap();
    let mut r = request("x", "A");
    let id = r.attempt_id.clone();
    let original = store.reserve(r.clone()).await.unwrap();
    assert_eq!(store.reserve(r.clone()).await.unwrap(), original);
    assert!(store.authorize_send(id.clone()).await.unwrap());
    assert!(!store.authorize_send(id.clone()).await.unwrap());
    assert_eq!(
        store.reserve(r.clone()).await.unwrap().state,
        AttemptState::MayHaveSent
    );
    r.model = "different".into();
    assert_eq!(store.reserve(r).await, Err(StoreError::Conflict));
}

#[tokio::test]
async fn db08_cancel_before_and_after_send_are_distinct() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(dir.path()).unwrap();
    store.save_profile(student("A")).await.unwrap();
    let id = store
        .reserve(request("a", "A"))
        .await
        .unwrap()
        .reservation
        .attempt_id;
    assert_eq!(
        store.cancel(id.clone()).await.unwrap().state,
        AttemptState::Released
    );
    assert!(!store.authorize_send(id.clone()).await.unwrap());
    assert_eq!(
        store.settle(id, Usage::default()).await,
        Err(StoreError::Conflict)
    );
    let id = store
        .reserve(request("b", "A"))
        .await
        .unwrap()
        .reservation
        .attempt_id;
    let (ok, cancelled) = tokio::join!(store.authorize_send(id.clone()), store.cancel(id));
    let state = cancelled.unwrap().state;
    if ok.unwrap() {
        assert_eq!(state, AttemptState::Pending);
    } else {
        assert_eq!(state, AttemptState::Released);
    }
}

#[tokio::test]
async fn db09_db10_delayed_usage_replaces_hold_once() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(dir.path()).unwrap();
    store.save_profile(student("A")).await.unwrap();
    let id = store
        .reserve(request("x", "A"))
        .await
        .unwrap()
        .reservation
        .attempt_id;
    assert!(store.authorize_send(id.clone()).await.unwrap());
    assert_eq!(
        store.cancel(id.clone()).await.unwrap().state,
        AttemptState::Pending
    );
    assert_eq!(
        store.reserve(request("y", "A")).await,
        Err(StoreError::BudgetExceeded)
    );
    let usage = Usage {
        cost_micros: 40,
        ..Default::default()
    };
    let settled = store.settle(id.clone(), usage).await.unwrap();
    assert_eq!(store.settle(id.clone(), usage).await.unwrap(), settled);
    assert_eq!(store.cancel(id.clone()).await.unwrap(), settled);
    assert_eq!(
        store.settle(id, Usage::default()).await,
        Err(StoreError::Conflict)
    );
    // 40 actual plus a single 60 hold. A duplicated fee would exceed 100.
    store.reserve(request("y", "A")).await.unwrap();
    store.authorize_send("y".into()).await.unwrap();
    store
        .settle(
            "y".into(),
            Usage {
                cost_micros: 82,
                ..usage
            },
        )
        .await
        .unwrap();
    assert_eq!(
        store.reserve(request("z", "A")).await,
        Err(StoreError::BudgetExceeded)
    );
}

fn child(dir: &Path, action: &str) {
    let output = Command::new(env::current_exe().unwrap())
        .args(["--exact", "subprocess"])
        .env("WXT_TEST_STORAGE_CASE", action)
        .env("WXT_TEST_STORAGE_DIR", dir)
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(17),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test]
async fn subprocess() {
    let Some(action) = env::var_os("WXT_TEST_STORAGE_CASE") else {
        // The same directory must also reject another writer in this process.
        let dir = tempdir().unwrap();
        let _owner = SqliteStore::open(dir.path()).unwrap();
        assert!(matches!(
            SqliteStore::open(dir.path()),
            Err(StoreError::Busy)
        ));
        return;
    };
    let dir = std::path::PathBuf::from(env::var_os("WXT_TEST_STORAGE_DIR").unwrap());
    match action.to_str().unwrap() {
        "wait-for-kill" => {
            let store = SqliteStore::open(&dir).unwrap();
            store.save_profile(student("A")).await.unwrap();
            store.reserve(request("interrupted", "A")).await.unwrap();
            assert!(store.authorize_send("interrupted".into()).await.unwrap());
            fs::write(dir.join("ready"), b"committed").unwrap();
            // EOF releases the child if its test parent unexpectedly exits.
            let mut line = String::new();
            std::io::stdin().read_line(&mut line).unwrap();
        }
        "contend" => assert!(matches!(SqliteStore::open(&dir), Err(StoreError::Busy))),
        "crash" => {
            let store = SqliteStore::open(&dir).unwrap();
            store.save_profile(student("A")).await.unwrap();
            store.save_profile(student("B")).await.unwrap();
            store.reserve(request("paid", "A")).await.unwrap();
            assert!(store.authorize_send("paid".into()).await.unwrap());
            let mut r = request("held", "B");
            r.estimated.cost_micros = 40;
            store.reserve(r).await.unwrap();
            // Bypass destructors exactly as on abrupt process termination.
            std::process::exit(17)
        }
        "uncommitted" => {
            let db = Connection::open(dir.join(DATABASE_FILE)).unwrap();
            db.execute_batch(
                "BEGIN IMMEDIATE;
                UPDATE student_profiles SET grade=9;
                DELETE FROM model_attempts;",
            )
            .unwrap();
            std::process::exit(17)
        }
        _ => panic!("unknown case"),
    }
    std::process::exit(17);
}

#[tokio::test]
async fn r17_process_killed_after_send_recovers_without_new_permission() {
    use std::{
        process::Stdio,
        time::{Duration, Instant},
    };
    let dir = tempdir().unwrap();
    let mut process = Command::new(env::current_exe().unwrap())
        .args(["--exact", "subprocess"])
        .env("WXT_TEST_STORAGE_CASE", "wait-for-kill")
        .env("WXT_TEST_STORAGE_DIR", dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !dir.path().join("ready").exists() {
        assert!(
            process.try_wait().unwrap().is_none(),
            "worker exited before send"
        );
        if Instant::now() >= deadline {
            let _ = process.kill();
            let _ = process.wait();
            panic!("worker failed to reach send boundary");
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    process.kill().unwrap();
    assert!(!process.wait().unwrap().success());
    let store = SqliteStore::open(dir.path()).unwrap();
    let existing = store.reserve(request("interrupted", "A")).await.unwrap();
    assert_eq!(existing.state, AttemptState::Pending);
    assert!(!store.authorize_send("interrupted".into()).await.unwrap());
    assert_eq!(
        store.reserve(request("new", "A")).await,
        Err(StoreError::BudgetExceeded)
    );
    store.shutdown().await.unwrap();
}

#[tokio::test]
async fn db03_db07_db11_process_lock_crash_recovery_and_rollback() {
    let dir = tempdir().unwrap();
    {
        let _owner = SqliteStore::open(dir.path()).unwrap();
        child(dir.path(), "contend");
    }
    child(dir.path(), "crash");
    child(dir.path(), "uncommitted");
    let store = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(
        store.get_profile("A".into()).await.unwrap().unwrap().grade,
        6
    );
    assert_eq!(
        store.get("paid".into()).await.unwrap().unwrap().state,
        AttemptState::Pending
    );
    assert_eq!(
        store.get("held".into()).await.unwrap().unwrap().state,
        AttemptState::Released
    );
    assert!(!store.authorize_send("paid".into()).await.unwrap());
    assert!(!store.authorize_send("held".into()).await.unwrap());
    assert_eq!(
        store.reserve(request("another", "A")).await,
        Err(StoreError::BudgetExceeded)
    );
}

#[test]
fn db14_reject_future_version_modified_migration_and_foreign_db() {
    let dir = tempdir().unwrap();
    let file = dir.path().join(DATABASE_FILE);
    drop(SqliteStore::open(dir.path()).unwrap());
    for sql in [
        "PRAGMA user_version=999",
        "UPDATE schema_migrations SET source='changed' WHERE version=1",
    ] {
        Connection::open(&file).unwrap().execute_batch(sql).unwrap();
        assert!(matches!(
            SqliteStore::open(dir.path()),
            Err(StoreError::Incompatible)
        ));
    }
    let dir = tempdir().unwrap();
    let file = dir.path().join(DATABASE_FILE);
    create_private_fixture(&file);
    Connection::open(&file)
        .unwrap()
        .execute_batch("CREATE TABLE other_app(x)")
        .unwrap();
    let original = fs::read(&file).unwrap();
    assert!(matches!(
        SqliteStore::open(dir.path()),
        Err(StoreError::Incompatible)
    ));
    assert_eq!(fs::read(&file).unwrap(), original);

    let dir = tempdir().unwrap();
    let file = dir.path().join(DATABASE_FILE);
    create_private_fixture(&file);
    let corrupt = [0x63; 1024];
    fs::write(&file, corrupt).unwrap();
    assert!(matches!(
        SqliteStore::open(dir.path()),
        Err(StoreError::Corrupt)
    ));
    assert_eq!(fs::read(&file).unwrap(), corrupt);
}

#[tokio::test]
async fn db16_reader_snapshot_does_not_block_writer_or_permanently_pin_wal() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(dir.path()).unwrap();
    let file = dir.path().join(DATABASE_FILE);
    let reader = Connection::open_with_flags(&file, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let count = || {
        reader
            .query_row("SELECT count(*) FROM student_profiles", [], |r| {
                r.get::<_, u32>(0)
            })
            .unwrap()
    };
    reader.execute_batch("BEGIN").unwrap();
    assert_eq!(count(), 0);
    for i in 0..80 {
        store.save_profile(student(&i.to_string())).await.unwrap();
    }
    assert_eq!(count(), 0);
    let pinned = store.checkpoint().await.unwrap();
    assert!(pinned.frames > pinned.checkpointed);
    reader.execute_batch("COMMIT").unwrap();
    assert_eq!(count(), 80);
    drop(reader);
    let recovered = store.checkpoint().await.unwrap();
    assert!(!recovered.busy);
    assert_eq!(recovered.frames, recovered.checkpointed);
    store.shutdown().await.unwrap();
    let wal = dir.path().join(format!("{DATABASE_FILE}-wal"));
    assert!(!wal.exists() || fs::metadata(wal).unwrap().len() == 0);
}

#[tokio::test]
async fn memory_and_sqlite_enforce_the_same_replay_and_amount_boundaries() {
    async fn contract(store: &(impl UsageLedger + ProfileRepository)) {
        let mut p = student("a");
        p.grade = 13;
        assert_eq!(
            store.save_profile(p.clone()).await,
            Err(StoreError::Invalid)
        );
        p.grade = 12;
        store.save_profile(p.clone()).await.unwrap();
        assert_eq!(store.save_profile(p.clone()).await.unwrap(), p);
        p.version = 3;
        assert_eq!(store.save_profile(p).await, Err(StoreError::Conflict));
        let mut invalid = request("bad", "a");
        invalid.estimated.input_tokens = u64::MAX;
        assert_eq!(store.reserve(invalid).await, Err(StoreError::Invalid));
        assert_eq!(store.get("bad".into()).await.unwrap(), None);
        let mut bad_id = request("bad-account", "a");
        bad_id.account.push(char::from(0));
        assert_eq!(store.reserve(bad_id).await, Err(StoreError::Invalid));

        // Commit both holds before the final bills arrive. A provider can
        // exceed its estimate and put their sum above i64::MAX.
        let mut first = request("one", "a");
        first.account_limit = Limit::default();
        let mut second = first.clone();
        second.attempt_id = "two".into();
        for r in [first.clone(), second.clone()] {
            let id = r.attempt_id.clone();
            let reserved = store.reserve(r.clone()).await.unwrap();
            assert_eq!(store.reserve(r).await.unwrap(), reserved);
            assert!(store.authorize_send(id.clone()).await.unwrap());
            assert!(!store.authorize_send(id).await.unwrap());
        }
        let actual = Usage {
            cost_micros: i64::MAX as u64,
            ..Default::default()
        };
        for r in [first, second] {
            let id = r.attempt_id.clone();
            assert_eq!(
                store.cancel(id.clone()).await.unwrap().state,
                AttemptState::Pending
            );
            let settled = store.settle(id.clone(), actual).await.unwrap();
            assert_eq!(store.reserve(r).await.unwrap(), settled);
            assert_eq!(store.settle(id.clone(), actual).await.unwrap(), settled);
            assert_eq!(
                store.settle(id, Usage::default()).await,
                Err(StoreError::Conflict)
            );
        }
        let mut next = request("three", "a");
        assert_eq!(
            store.reserve(next.clone()).await,
            Err(StoreError::BudgetExceeded)
        );
        next.account = "independent".into();
        store.reserve(next).await.unwrap();
    }

    let dir = tempdir().unwrap();
    contract(&wxt_engine::memory::MemoryStore::default()).await;
    contract(&SqliteStore::open(dir.path()).unwrap()).await;
}

#[tokio::test]
async fn m1_lists_m0_profiles_in_creation_order_even_with_repeated_names_and_isolates_preferences()
{
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(dir.path()).unwrap();
    assert!(store.profiles().await.unwrap().is_empty());
    let a = student("a");
    let b = student("b");
    store.save_profile(b.clone()).await.unwrap();
    store.save_profile(a.clone()).await.unwrap();
    let brief = Preferences {
        brief: true,
        allow_extension: false,
    };
    store.save_preferences(b.id.clone(), brief).await.unwrap();
    let actual = Usage {
        cost_micros: 20,
        ..Usage::default()
    };
    store.reserve(request("old", "a")).await.unwrap();
    assert!(store.authorize_send("old".into()).await.unwrap());
    store.settle("old".into(), actual).await.unwrap();
    store.reserve(request("interrupted", "b")).await.unwrap();
    assert!(store.authorize_send("interrupted".into()).await.unwrap());
    store.shutdown().await.unwrap();

    // Reconstruct the M0 schema without the new table or its version record.
    // Keep the actual profile, settings and attempt rows from above.
    let old = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    old.execute_batch(
        "BEGIN IMMEDIATE;
         DROP TRIGGER lineage_changed;
         DROP TRIGGER lineage_created;
         DROP TRIGGER portable_profile_created;
         DROP TABLE turn_lineage;
         DROP TABLE discovery_choices;
         DROP TABLE portable_profiles;
         DROP TABLE learning_evidence;
         DROP TABLE learning_events;
         DROP TABLE learning_jobs;
         DROP TABLE memory_tombstones;
         DROP TABLE learning_sources;
         DROP TABLE memory_permissions;
         DROP TABLE account_limits;
         DELETE FROM schema_migrations WHERE version>=3;
         UPDATE schema_migrations SET app_version='0.1.0-dev.0';
         PRAGMA user_version=2;
         COMMIT;",
    )
    .unwrap();
    drop(old);
    let store = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(store.profiles().await.unwrap(), [b.clone(), a.clone()]);
    assert_eq!(store.get_preferences(a.id).await.unwrap(), None);
    assert_eq!(store.get_preferences(b.id).await.unwrap(), Some(brief));
    assert_eq!(
        store.limits("home".into(), None, None).await.unwrap(),
        (100, 60)
    );
    let totals = store.usage("home".into(), None).await.unwrap();
    assert_eq!(totals.confirmed, actual);
    assert_eq!(totals.pending, request("interrupted", "b").estimated);
    assert_eq!((totals.confirmed_requests, totals.pending_requests), (1, 1));
    let backup = fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("before-upgrade-v2-")
                && p.extension().is_some_and(|s| s == "sqlite3")
        })
        .unwrap();
    let snapshot = Connection::open_with_flags(backup, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert_eq!(
        snapshot
            .query_row("PRAGMA user_version", [], |row| row.get::<_, u32>(0))
            .unwrap(),
        2
    );
    assert_eq!(
        snapshot
            .query_row(
                "SELECT state FROM model_attempts WHERE attempt_id='interrupted'",
                [],
                |row| row.get::<_, String>(0)
            )
            .unwrap(),
        "sending"
    );
    store.shutdown().await.unwrap();
}

#[tokio::test]
async fn m1_limits_preserve_omitted_fields_per_account_and_reject_invalid_updates_atomically() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(
        store.limits("home".into(), Some(3), None).await.unwrap(),
        (3, 60)
    );
    assert_eq!(
        store.limits("home".into(), None, Some(5)).await.unwrap(),
        (3, 5)
    );
    assert_eq!(
        store.limits("other".into(), None, None).await.unwrap(),
        (100, 60)
    );
    assert_eq!(
        store.limits(" ".into(), None, None).await,
        Err(StoreError::Invalid)
    );
    for (fen, requests) in [(0, 1), (1, 0), (10_001, 1), (1, 1_001), (u64::MAX, 1)] {
        assert_eq!(
            store.limits("home".into(), Some(fen), Some(requests)).await,
            Err(StoreError::Invalid)
        );
    }
    store.shutdown().await.unwrap();
    let store = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(
        store.limits("home".into(), None, None).await.unwrap(),
        (3, 5)
    );
    assert_eq!(
        store
            .limits("other".into(), Some(10_000), Some(1_000))
            .await
            .unwrap(),
        (10_000, 1_000)
    );
    assert_eq!(
        store.limits("home".into(), Some(10), None).await.unwrap(),
        (10, 5)
    );
    assert_eq!(
        store.usage("home".into(), None).await.unwrap(),
        Default::default()
    );
}

#[tokio::test]
async fn m1_persisted_limits_cover_other_profiles_and_pending_holds_after_restart() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(dir.path()).unwrap();
    store.save_profile(student("a")).await.unwrap();
    store.save_profile(student("b")).await.unwrap();
    store.limits("home".into(), Some(1), Some(1)).await.unwrap();
    let mut first = request("first", "a");
    first.account_limit = Limit::default();
    first.estimated.cost_micros = 7_000;
    store.reserve(first.clone()).await.unwrap();
    assert!(store.authorize_send("first".into()).await.unwrap());
    store.shutdown().await.unwrap();

    let store = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(
        store.limits("home".into(), None, None).await.unwrap(),
        (1, 1)
    );
    let mut next = request("second", "b");
    next.account_limit = Limit::default();
    next.estimated.cost_micros = 3_000;
    // Even an outdated, permissive caller cannot override the account ceiling.
    assert_eq!(
        store.reserve(next.clone()).await,
        Err(StoreError::BudgetExceeded)
    );
    assert_eq!(
        store.limits("home".into(), None, Some(2)).await.unwrap(),
        (1, 2)
    );
    next.estimated.cost_micros += 1;
    assert_eq!(
        store.reserve(next.clone()).await,
        Err(StoreError::BudgetExceeded)
    );
    next.estimated.cost_micros -= 1;
    store.reserve(next).await.unwrap();
    // Changing the policy must not affect exact replays or renew permission.
    assert_eq!(
        store.reserve(first).await.unwrap().state,
        AttemptState::Pending
    );
    assert!(!store.authorize_send("first".into()).await.unwrap());
    let totals = store.usage("home".into(), None).await.unwrap();
    assert_eq!((totals.pending_requests, totals.reserved_requests), (1, 1));
    assert_eq!(
        totals.pending.cost_micros + totals.reserved.cost_micros,
        10_000
    );
}

#[tokio::test]
async fn m1_malformed_profile_cannot_be_displayed_on_reopen() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(dir.path()).unwrap();
    store.save_profile(student("a")).await.unwrap();
    store.shutdown().await.unwrap();
    let file = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
    file.execute("UPDATE student_profiles SET nickname=?", ["bad\x1b[0m"])
        .unwrap();
    drop(file);
    let store = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(store.profiles().await, Err(StoreError::Corrupt));
    assert_eq!(
        store.get_profile("a".into()).await,
        Err(StoreError::Corrupt)
    );
}

#[tokio::test]
async fn m1_usage_is_scoped_and_late_settlement_replaces_one_hold_across_restarts() {
    use wxt_local::UsageReport;
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(dir.path()).unwrap();
    for id in ["a", "b"] {
        store.save_profile(student(id)).await.unwrap();
    }
    for (id, who) in [
        ("aborted", "a"),
        ("late", "a"),
        ("confirmed", "a"),
        ("sending", "b"),
        ("reserved", "b"),
        ("foreign", "b"),
    ] {
        let mut r = request(id, who);
        r.account_limit = Limit::default();
        if id == "foreign" {
            r.account = "other".into();
        }
        store.reserve(r).await.unwrap();
        if !matches!(id, "aborted" | "reserved") {
            assert!(store.authorize_send(id.into()).await.unwrap());
        }
    }
    store.cancel("aborted".into()).await.unwrap();
    store.cancel("late".into()).await.unwrap();
    let bill = Usage {
        input_tokens: 8,
        output_tokens: 6,
        cost_micros: 20,
    };
    store.settle("confirmed".into(), bill).await.unwrap();
    let hold = request("x", "a").estimated;
    let a = UsageReport {
        confirmed: bill,
        confirmed_requests: 1,
        pending: hold,
        pending_requests: 1,
        ..Default::default()
    };
    assert_eq!(
        store.usage("home".into(), Some("a".into())).await.unwrap(),
        a
    );
    let b = UsageReport {
        pending: hold,
        pending_requests: 1,
        reserved: hold,
        reserved_requests: 1,
        ..Default::default()
    };
    assert_eq!(
        store.usage("home".into(), Some("b".into())).await.unwrap(),
        b
    );
    let both = UsageReport {
        pending: Usage {
            input_tokens: 20,
            output_tokens: 20,
            cost_micros: 120,
        },
        pending_requests: 2,
        reserved: hold,
        reserved_requests: 1,
        ..a
    };
    assert_eq!(store.usage("home".into(), None).await.unwrap(), both);
    assert_eq!(store.usage("".into(), None).await, Err(StoreError::Invalid));
    assert_eq!(
        store.usage("home".into(), Some("missing".into())).await,
        Err(StoreError::NotFound)
    );
    assert_eq!(
        store.usage("unknown".into(), None).await.unwrap(),
        UsageReport::default()
    );
    store.shutdown().await.unwrap();

    let store = SqliteStore::open(dir.path()).unwrap();
    // Recovery releases only the unregistered hold. The other three entries
    // stay charged or pending and the foreign account stays separate.
    assert_eq!(
        store.usage("home".into(), None).await.unwrap(),
        UsageReport {
            reserved: Usage::default(),
            reserved_requests: 0,
            ..both
        }
    );
    for _ in 0..2 {
        store.settle("late".into(), bill).await.unwrap();
    }
    assert_eq!(
        store.usage("home".into(), Some("a".into())).await.unwrap(),
        UsageReport {
            confirmed: Usage {
                input_tokens: 16,
                output_tokens: 12,
                cost_micros: 40
            },
            confirmed_requests: 2,
            ..Default::default()
        }
    );
    assert_eq!(
        store
            .usage("other".into(), None)
            .await
            .unwrap()
            .pending_requests,
        1
    );
}

#[tokio::test]
async fn m1_usage_integers_never_wrap_or_round_down() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(dir.path()).unwrap();
    store.save_profile(student("a")).await.unwrap();
    for id in ["a1", "a2", "a3"] {
        let mut r = request(id, "a");
        r.account_limit = Limit::default();
        store.reserve(r).await.unwrap();
        assert!(store.authorize_send(id.into()).await.unwrap());
    }
    let actual = Usage {
        cost_micros: i64::MAX as u64,
        ..Default::default()
    };
    for id in ["a1", "a2", "a3"] {
        store.settle(id.into(), actual).await.unwrap();
    }
    assert_eq!(
        store.usage("home".into(), None).await,
        Err(StoreError::BudgetExceeded)
    );
}

#[cfg(unix)]
#[tokio::test]
async fn shared_database_pages_are_rejected_without_changing_permissions_or_contents() {
    use std::os::unix::fs::PermissionsExt;
    for file in [
        DATABASE_FILE,
        "wenxingtu.sqlite3-wal",
        "wenxingtu.sqlite3-shm",
        "wenxingtu.sqlite3-journal",
    ] {
        let dir = tempdir().unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
        let db = SqliteStore::open(dir.path()).unwrap();
        db.shutdown().await.unwrap();
        let path = dir.path().join(file);
        if file != DATABASE_FILE {
            fs::write(&path, b"recovery").unwrap();
        }
        let original = fs::read(&path).unwrap();
        for mode in [0o640, 0o604, 0o644, 0o666] {
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            assert!(matches!(
                SqliteStore::open(dir.path()),
                Err(StoreError::Unavailable)
            ));
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                mode
            );
            assert_eq!(fs::read(&path).unwrap(), original);
        }
        assert_eq!(
            fs::metadata(dir.path()).unwrap().permissions().mode() & 0o777,
            0o755
        );
    }
}

#[tokio::test]
async fn cli_mode_survives_renames_and_rejects_both_legacy_misclassification_and_mixed_stores() {
    for replay in [true, false] {
        let dir = tempdir().unwrap();
        let initial = dir.path().join("initial");
        let renamed = dir.path().join("elsewhere");
        let db = SqliteStore::open(&initial).unwrap();
        db.ensure_mode(replay).await.unwrap();
        assert_eq!(db.ensure_mode(!replay).await, Err(StoreError::Conflict));
        db.shutdown().await.unwrap();
        fs::rename(&initial, &renamed).unwrap();
        let db = SqliteStore::open(&renamed).unwrap();
        assert_eq!(db.ensure_mode(!replay).await, Err(StoreError::Conflict));
        db.ensure_mode(replay).await.unwrap();
        db.shutdown().await.unwrap();

        let db = SqliteStore::open(&initial).unwrap();
        let (account, other) = if replay {
            ("offline", "deepseek")
        } else {
            ("deepseek", "offline")
        };
        db.limits(account.into(), Some(42), Some(8)).await.unwrap();
        assert_eq!(db.ensure_mode(!replay).await, Err(StoreError::Conflict));
        db.ensure_mode(replay).await.unwrap();
        assert_eq!(
            db.limits(account.into(), None, None).await.unwrap(),
            (42, 8)
        );
        db.limits(other.into(), Some(21), Some(4)).await.unwrap();
        for expected in [false, true] {
            assert_eq!(db.ensure_mode(expected).await, Err(StoreError::Conflict));
        }
        assert_eq!(db.limits(other.into(), None, None).await.unwrap(), (21, 4));
    }
}

#[test]
fn existing_empty_database_and_orphan_recovery_files_are_not_new_stores() {
    for name in [
        DATABASE_FILE,
        "wenxingtu.sqlite3-wal",
        "wenxingtu.sqlite3-shm",
        "wenxingtu.sqlite3-journal",
    ] {
        let dir = tempdir().unwrap();
        let path = dir.path().join(name);
        create_private_fixture(&path);
        if name != DATABASE_FILE {
            fs::write(&path, b"synthetic recovery data").unwrap();
        }
        let before = fs::read(&path).unwrap();
        assert!(
            matches!(SqliteStore::open(dir.path()), Err(StoreError::Corrupt)),
            "{name}"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        if name != DATABASE_FILE {
            assert!(!dir.path().join(DATABASE_FILE).exists());
        }
    }
}

#[tokio::test]
async fn historical_attempts_without_limits_cannot_be_reclassified_as_another_cli_mode() {
    for (account, replay) in [("offline", true), ("deepseek", false)] {
        let dir = tempdir().unwrap();
        let db = SqliteStore::open(dir.path()).unwrap();
        db.save_profile(student("a")).await.unwrap();
        let mut attempt = request("before-limits", "a");
        attempt.account = account.into();
        db.reserve(attempt).await.unwrap();
        assert!(db.authorize_send("before-limits".into()).await.unwrap());
        db.shutdown().await.unwrap();
        let db = SqliteStore::open(dir.path()).unwrap();
        assert_eq!(db.ensure_mode(!replay).await, Err(StoreError::Conflict));
        db.ensure_mode(replay).await.unwrap();
        assert_eq!(
            db.usage(account.into(), None)
                .await
                .unwrap()
                .pending_requests,
            1
        );
    }
}

#[tokio::test]
async fn multiple_live_provider_accounts_coexist_but_never_mix_with_offline_replay() {
    let dir = tempdir().unwrap();
    let db = SqliteStore::open(dir.path()).unwrap();
    for account in ["deepseek", "openai", "anthropic", "gemini", "openai-compat", "local"] {
        db.ensure_mode_for(false, account.into()).await.unwrap();
    }
    assert_eq!(db.ensure_mode(true).await, Err(StoreError::Conflict));
    assert_eq!(
        db.ensure_mode_for(true, "offline".into()).await,
        Err(StoreError::Conflict)
    );
    assert_eq!(
        db.ensure_mode_for(false, "offline".into()).await,
        Err(StoreError::Invalid)
    );
    db.shutdown().await.unwrap();
}
