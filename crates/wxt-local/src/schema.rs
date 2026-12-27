use std::{
    fs::{self, File, OpenOptions, TryLockError},
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rusqlite::{
    Connection, OpenFlags, TransactionBehavior,
    backup::{Backup, StepResult},
    params,
};
use wxt_engine::ledger::StoreError;

use crate::DbResult;

pub const DATABASE_FILE: &str = "wenxingtu.sqlite3";
const APP_ID: i64 = 0x57585430; // WXT0
const MIGRATIONS: &[(&str, &str)] = &[
    ("profiles", include_str!("../migrations/0001_profiles.sql")),
    ("ledger", include_str!("../migrations/0002_ledger.sql")),
    ("limits", include_str!("../migrations/0003_limits.sql")),
    ("memory", include_str!("../migrations/0004_memory.sql")),
    (
        "portability",
        include_str!("../migrations/0005_portability.sql"),
    ),
];

fn private_file(path: &Path, exclusive: bool) -> DbResult<File> {
    let mut options = OpenOptions::new();
    options
        .create(true)
        .create_new(exclusive)
        .read(true)
        .write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    Ok(options.open(path)?)
}

// On Unix an in-flight fork can briefly inherit the *same open file
// description* before exec closes it. Closing the writer's fd alone then
// leaves flock held until the child execs. Release the lease explicitly
// while we still own it, after the SQLite connection has been closed.
pub(super) struct WriterLock(File);

impl Drop for WriterLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

pub(super) fn open(dir: &Path) -> DbResult<(Connection, WriterLock)> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(dir)?;
    // The host must choose a private directory. Reject an existing link or
    // special file before touching SQLite (including its recovery sidecars).
    if !dir.symlink_metadata()?.is_dir() {
        return Err(StoreError::Unavailable.into());
    }
    for name in [
        "writer.lock",
        DATABASE_FILE,
        "wenxingtu.sqlite3-wal",
        "wenxingtu.sqlite3-shm",
        "wenxingtu.sqlite3-journal",
    ] {
        match dir.join(name).symlink_metadata() {
            Ok(meta) if meta.is_file() => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    // A 0755 parent can contain a private file. Check actual
                    // database pages, not the directory, and never chmod a
                    // user-owned file implicitly during recovery.
                    if meta.nlink() != 1 || (name != "writer.lock" && meta.mode() & 0o077 != 0) {
                        return Err(StoreError::Unavailable.into());
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err(StoreError::Unavailable.into()),
        }
    }
    let lock = private_file(&dir.join("writer.lock"), false)?;
    lock.try_lock().map_err(|e| match e {
        TryLockError::WouldBlock => StoreError::Busy,
        TryLockError::Error(_) => StoreError::Unavailable,
    })?;

    let lock = WriterLock(lock);
    let path = dir.join(DATABASE_FILE);
    if path.try_exists()? {
        // SQLite would silently initialize a truncated main file. Check
        // before opening it, so recovery artifacts are left untouched.
        if path.metadata()?.len() == 0 {
            return Err(StoreError::Corrupt.into());
        }
    } else {
        for suffix in ["-wal", "-shm", "-journal"] {
            if dir.join(format!("{DATABASE_FILE}{suffix}")).try_exists()? {
                return Err(StoreError::Corrupt.into());
            }
        }
        private_file(&path, true)?;
    }
    // The file was created privately above. Never interpret a directory
    // beginning with "file:" as a SQLite URI and write to a different path.
    let mut conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    conn.busy_timeout(Duration::from_secs(3))?;
    conn.execute_batch(
        "PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON; PRAGMA secure_delete=ON;",
    )?;
    let version = verify_history(&conn, MIGRATIONS)?;

    let mode: String =
        conn.pragma_update_and_check(None, "journal_mode", "wal", |row| row.get(0))?;
    conn.pragma_update(None, "synchronous", "FULL")?;
    if mode != "wal" || flag(&conn, "foreign_keys")? != 1 || flag(&conn, "synchronous")? != 2 {
        return Err(StoreError::Unavailable.into());
    }
    if version < MIGRATIONS.len() {
        // v4 introduced private text. Keep that snapshot in an unnamed
        // SQLite temporary database, deleted on close, including process
        // exit. A failed migration rolls back the original in its own WAL.
        let _private_snapshot = if version >= 4 {
            let mut snapshot = Connection::open("")?;
            checked_copy(&conn, &mut snapshot, version)?;
            Some(snapshot)
        } else {
            if version > 0 {
                backup(&conn, dir, version)?;
            }
            None
        };
        migrate(&mut conn, MIGRATIONS, version)?;
    }
    check(&conn)?;
    // We hold the process lock. Only an uncommitted send permission can
    // release the hold. Any request past the send gate might have been billed.
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    crate::memory::recover(&tx)?;
    tx.execute(
        "UPDATE model_attempts SET state=CASE state
           WHEN 'reserved' THEN 'released' WHEN 'sending' THEN 'pending' END
         WHERE state IN ('reserved','sending')",
        [],
    )?;
    tx.commit()?;
    Ok((conn, lock))
}

fn flag(conn: &Connection, name: &str) -> rusqlite::Result<i64> {
    conn.pragma_query_value(None, name, |r| r.get(0))
}

fn verify_history(conn: &Connection, scripts: &[(&str, &str)]) -> DbResult<usize> {
    let id = flag(conn, "application_id")?;
    let version =
        usize::try_from(flag(conn, "user_version")?).map_err(|_| StoreError::Incompatible)?;
    if id == 0 && version == 0 {
        let objects: i64 =
            conn.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get(0))?;
        if objects == 0 {
            return Ok(0);
        }
    }
    if id != APP_ID || version == 0 || version > scripts.len() {
        return Err(StoreError::Incompatible.into());
    }
    let mut stmt =
        conn.prepare("SELECT version,name,source FROM schema_migrations ORDER BY version")?;
    let mut rows = stmt.query([])?;
    // Store the exact normalized scripts so that edited or reordered published
    // migrations are rejected, including after migrating between OSes.
    for (i, (name, sql)) in scripts[..version].iter().enumerate() {
        let row = rows.next()?.ok_or(StoreError::Corrupt)?;
        if row.get::<_, usize>(0)? != i + 1
            || row.get::<_, String>(1)? != *name
            || row.get::<_, String>(2)? != sql.replace("\r\n", "\n")
        {
            return Err(StoreError::Incompatible.into());
        }
    }
    if rows.next()?.is_some() {
        return Err(StoreError::Corrupt.into());
    }
    Ok(version)
}

fn migrate(conn: &mut Connection, scripts: &[(&str, &str)], from: usize) -> DbResult<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.pragma_update(None, "application_id", APP_ID)?;
    for (idx, (name, sql)) in scripts.iter().enumerate().skip(from) {
        tx.execute_batch(sql)?;
        tx.execute(
            "INSERT INTO schema_migrations(version, name, source, app_version) VALUES(?,?,?,?)",
            params![
                idx + 1,
                name,
                sql.replace("\r\n", "\n"),
                env!("CARGO_PKG_VERSION")
            ],
        )?;
        tx.pragma_update(None, "user_version", idx + 1)?;
    }
    verify_history(&tx, scripts)?;
    integrity(&tx)?;
    tx.commit()?;
    Ok(())
}

fn check(conn: &Connection) -> DbResult<()> {
    let result: String = conn.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
    if result != "ok" || conn.prepare("PRAGMA foreign_key_check")?.exists([])? {
        return Err(StoreError::Corrupt.into());
    }
    Ok(())
}

fn integrity(conn: &Connection) -> DbResult<()> {
    let result: String = conn.query_row("PRAGMA integrity_check(1)", [], |r| r.get(0))?;
    if result != "ok" || conn.prepare("PRAGMA foreign_key_check")?.exists([])? {
        return Err(StoreError::Corrupt.into());
    }
    Ok(())
}

fn checked_copy(conn: &Connection, snapshot: &mut Connection, version: usize) -> DbResult<()> {
    if Backup::new(conn, snapshot)?.step(-1)? != StepResult::Done {
        return Err(StoreError::Busy.into());
    }
    integrity(snapshot)?;
    if verify_history(snapshot, MIGRATIONS)? != version {
        return Err(StoreError::Corrupt.into());
    }
    Ok(())
}

fn backup(conn: &Connection, dir: &Path, version: usize) -> DbResult<()> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| StoreError::Unavailable)?
        .as_nanos();
    let path = dir.join(format!("before-upgrade-v{version}-{stamp}.sqlite3"));
    if path.try_exists()? {
        return Err(StoreError::Unavailable.into());
    }
    // A crash during the copy must never leave a seemingly finished backup.
    let partial = path.with_extension("partial");
    private_file(&partial, true)?;
    let result = (|| -> DbResult<()> {
        let mut snapshot =
            Connection::open_with_flags(&partial, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        checked_copy(conn, &mut snapshot, version)?;
        snapshot.close().map_err(|(_, err)| err)?;
        fs::rename(&partial, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(partial);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn unlock_does_not_wait_for_a_forked_descriptor_to_close() {
        let dir = tempfile::tempdir().unwrap();
        let (conn, lock) = open(dir.path()).unwrap();
        // A held duplicate shares the original file description exactly
        // like an inherited descriptor between fork and exec.
        let inherited = lock.0.try_clone().unwrap();
        assert!(matches!(
            open(dir.path()),
            Err(crate::DbError(StoreError::Busy))
        ));
        drop(conn);
        drop(lock);
        let (next, next_lock) = open(dir.path()).unwrap();
        drop(inherited);
        assert!(matches!(
            open(dir.path()),
            Err(crate::DbError(StoreError::Busy))
        ));
        drop(next);
        drop(next_lock);
    }

    #[test]
    fn upgrade_v3_preserves_limits_and_never_grants_consent_or_snapshots_new_records() {
        let dir = tempfile::tempdir().unwrap();
        private_file(&dir.path().join(DATABASE_FILE), true).unwrap();
        let mut old = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
        migrate(&mut old, &MIGRATIONS[..3], 0).unwrap();
        old.execute_batch(
            "INSERT INTO student_profiles VALUES('a','小禾',6,'zh-CN',1);
            INSERT INTO account_limits VALUES('deepseek',30,15);",
        )
        .unwrap();
        drop(old);
        let (db, _lock) = open(dir.path()).unwrap();
        assert_eq!(verify_history(&db, MIGRATIONS).unwrap(), MIGRATIONS.len());
        assert_eq!(
            db.query_row("SELECT max_requests FROM account_limits", [], |row| row
                .get::<_, usize>(
                0
            ))
            .unwrap(),
            15
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM memory_permissions", [], |row| row
                .get::<_, usize>(
                0
            ))
            .unwrap(),
            0
        );
        let snapshot = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("before-upgrade-v3-")
            })
            .unwrap();
        let snapshot =
            Connection::open_with_flags(snapshot, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        assert_eq!(verify_history(&snapshot, MIGRATIONS).unwrap(), 3);
        assert!(snapshot.prepare("SELECT * FROM learning_sources").is_err());
    }

    #[test]
    fn upgrade_v4_preserves_records_and_tombstones_without_retaining_private_backup() {
        let dir = tempfile::tempdir().unwrap();
        private_file(&dir.path().join(DATABASE_FILE), true).unwrap();
        let mut old = Connection::open(dir.path().join(DATABASE_FILE)).unwrap();
        migrate(&mut old, &MIGRATIONS[..4], 0).unwrap();
        old.execute_batch("PRAGMA journal_mode=WAL;
            INSERT INTO student_profiles VALUES('a','小禾',6,'zh-CN',1);
            INSERT INTO memory_permissions VALUES('a',3,1);
            INSERT INTO memory_tombstones VALUES('a','gone');
            INSERT INTO learning_sources(student_id,generation,turn_id,branch,branch_position,version,
            question,answer,displayed_bytes,prior_hint,quoted,revision)
            VALUES('a',3,'kept','branch',1,'','更正后的问题','',0,0,1,3);").unwrap();
        let mut copy = Connection::open("").unwrap();
        checked_copy(&old, &mut copy, 4).unwrap();
        assert_eq!(
            copy.query_row("SELECT question FROM learning_sources", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            "更正后的问题"
        );
        drop(copy);
        drop(old);
        let uid = {
            let (db, _lock) = open(dir.path()).unwrap();
            assert_eq!(verify_history(&db, MIGRATIONS).unwrap(), MIGRATIONS.len());
            assert!(
                db.prepare(
                    "SELECT 1 FROM learning_sources s JOIN turn_lineage l
                ON s.id=l.record_id JOIN memory_permissions p ON p.student_id=s.student_id
                WHERE s.question='更正后的问题' AND s.revision=3 AND l.revision=s.revision
                AND p.active=0 AND length(l.uid)=32 AND s.quoted=1"
                )
                .unwrap()
                .exists([])
                .unwrap()
            );
            assert!(
                db.prepare("SELECT 1 FROM memory_tombstones WHERE turn_id='gone'")
                    .unwrap()
                    .exists([])
                    .unwrap()
            );
            db.query_row("SELECT uid FROM portable_profiles", [], |r| {
                r.get::<_, String>(0)
            })
            .unwrap()
        };
        assert!(fs::read_dir(dir.path()).unwrap().all(|e| {
            !e.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("before-upgrade-")
        }));
        let (db, _lock) = open(dir.path()).unwrap();
        assert_eq!(
            db.query_row("SELECT uid FROM portable_profiles", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            uid
        );
    }

    #[test]
    fn db13_interrupted_upgrade_keeps_old_schema_and_retry_creates_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(DATABASE_FILE);
        private_file(&file, true).unwrap();
        let mut db = Connection::open(&file).unwrap();
        migrate(&mut db, &MIGRATIONS[..1], 0).unwrap();
        db.execute(
            "INSERT INTO student_profiles VALUES ('a','小禾',6,'zh-CN',1)",
            [],
        )
        .unwrap();
        let broken = [
            MIGRATIONS[0],
            (
                "fault",
                "ALTER TABLE student_profiles ADD COLUMN leaked TEXT; INSERT INTO missing VALUES (1);",
            ),
        ];
        assert!(migrate(&mut db, &broken, 1).is_err());
        assert_eq!(verify_history(&db, MIGRATIONS).unwrap(), 1);
        assert!(db.prepare("SELECT leaked FROM student_profiles").is_err());
        drop(db);

        let (upgraded, _lock) = open(dir.path()).unwrap();
        assert_eq!(
            verify_history(&upgraded, MIGRATIONS).unwrap(),
            MIGRATIONS.len()
        );
        let path = fs::read_dir(dir.path())
            .unwrap()
            .map(|p| p.unwrap().path())
            .find(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("before-")
                    && p.extension().is_some_and(|ext| ext == "sqlite3")
            })
            .unwrap();
        let snapshot = Connection::open(path).unwrap();
        assert_eq!(verify_history(&snapshot, MIGRATIONS).unwrap(), 1);
        for db in [upgraded, snapshot] {
            assert_eq!(
                db.query_row("SELECT nickname FROM student_profiles", [], |row| row
                    .get::<_, String>(0))
                    .unwrap(),
                "小禾"
            );
        }
    }
}
