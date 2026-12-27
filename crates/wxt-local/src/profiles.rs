use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use wxt_domain::{Preferences, StudentId, StudentProfile};
use wxt_engine::ledger::{ProfileRepository, SettingsStore, StoreError, StoreFuture};

use crate::{DbResult, Priority, SqliteStore};

fn decode(row: &Row<'_>) -> DbResult<StudentProfile> {
    let profile = StudentProfile {
        id: StudentId(row.get(0)?),
        nickname: row.get(1)?,
        grade: row.get(2)?,
        language: row.get(3)?,
        version: row.get(4)?,
    };
    if !profile.is_valid() {
        // Never render malformed fields (including terminal controls) in a profile list.
        return Err(StoreError::Corrupt.into());
    }
    Ok(profile)
}

pub(crate) fn load(conn: &Connection, id: &StudentId) -> DbResult<Option<StudentProfile>> {
    let mut stmt = conn.prepare_cached(
        "SELECT student_id,nickname,grade,language,version FROM student_profiles WHERE student_id=?"
    )?;
    stmt.query([&id.0])?.next()?.map(decode).transpose()
}

impl SqliteStore {
    /// Stable listing for local selection. A nickname can be shared by multiple students.
    pub async fn profiles(&self) -> Result<Vec<StudentProfile>, StoreError> {
        self.submit(Priority::Normal, |conn| {
            let mut stmt = conn.prepare_cached(
                "SELECT student_id,nickname,grade,language,version FROM student_profiles ORDER BY rowid"
            )?;
            let mut rows = stmt.query([])?;
            let mut profiles = Vec::new();
            while let Some(row) = rows.next()? {
                profiles.push(decode(row)?);
            }
            Ok(profiles)
        }).await
    }
}

pub(super) fn require_student(conn: &Connection, id: &StudentId) -> DbResult<()> {
    if !conn
        .prepare_cached("SELECT 1 FROM student_profiles WHERE student_id=?")?
        .exists([&id.0])?
    {
        return Err(StoreError::NotFound.into());
    }
    Ok(())
}

impl ProfileRepository for SqliteStore {
    fn save_profile(&self, profile: StudentProfile) -> StoreFuture<'_, StudentProfile> {
        self.submit(Priority::Normal, move |conn| {
            if !profile.is_valid() {
                return Err(StoreError::Invalid.into());
            }
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let old = load(&tx, &profile.id)?;
            if old.as_ref() == Some(&profile) {
                return Ok(profile);
            }
            if profile.version != old.as_ref().map_or(1, |p| p.version + 1) {
                return Err(StoreError::Conflict.into());
            }
            tx.execute(
                "INSERT INTO student_profiles(student_id,nickname,grade,language,version)
                 VALUES(?,?,?,?,?) ON CONFLICT(student_id) DO UPDATE SET
                 nickname=excluded.nickname, grade=excluded.grade,
                 language=excluded.language, version=excluded.version",
                params![
                    profile.id.0,
                    profile.nickname,
                    profile.grade,
                    profile.language,
                    profile.version
                ],
            )?;
            tx.commit()?;
            Ok(profile)
        })
    }

    fn get_profile(&self, id: StudentId) -> StoreFuture<'_, Option<StudentProfile>> {
        self.submit(Priority::Normal, move |conn| load(conn, &id))
    }
}

impl SettingsStore for SqliteStore {
    fn save_preferences(&self, id: StudentId, preferences: Preferences) -> StoreFuture<'_, ()> {
        self.submit(Priority::Normal, move |conn| {
            require_student(conn, &id)?;
            conn.execute(
                "INSERT INTO preferences(student_id,concise,allow_extensions)
                 VALUES(?,?,?) ON CONFLICT(student_id) DO UPDATE SET
                 concise=excluded.concise, allow_extensions=excluded.allow_extensions",
                params![id.0, preferences.brief, preferences.allow_extension],
            )?;
            Ok(())
        })
    }

    fn get_preferences(&self, id: StudentId) -> StoreFuture<'_, Option<Preferences>> {
        self.submit(Priority::Normal, move |conn| {
            Ok(conn
                .query_row(
                    "SELECT concise,allow_extensions FROM preferences WHERE student_id=?",
                    [id.0],
                    |r| {
                        Ok(Preferences {
                            brief: r.get(0)?,
                            allow_extension: r.get(1)?,
                        })
                    },
                )
                .optional()?)
        })
    }

    fn bind_credential(&self, account: String, slot: u32) -> StoreFuture<'_, ()> {
        self.submit(Priority::Normal, move |conn| {
            if account.trim().is_empty()
                || account.len() > 256
                || account.chars().any(char::is_control)
            {
                return Err(StoreError::Invalid.into());
            }
            conn.execute(
                "INSERT INTO account_slots(account,slot) VALUES(?,?)
                 ON CONFLICT(account) DO UPDATE SET slot=excluded.slot",
                params![account, slot],
            )?;
            Ok(())
        })
    }

    fn credential_slot(&self, account: String) -> StoreFuture<'_, Option<u32>> {
        self.submit(Priority::Normal, move |conn| {
            Ok(conn
                .query_row(
                    "SELECT slot FROM account_slots WHERE account=?",
                    [account],
                    |r| r.get(0),
                )
                .optional()?)
        })
    }
}
