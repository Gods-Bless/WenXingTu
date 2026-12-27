//! Store only stable public topic keys for a single student. A skipped
//! suggestion stays skipped, even if an older "seen" notification arrives.
use crate::{DbResult, Priority, SqliteStore};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use wxt_domain::StudentId;
use wxt_engine::ledger::StoreError;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Discovery {
    pub off: bool,
    pub seen: Vec<String>,
    pub skipped: Vec<String>,
}

pub enum Decision {
    Off,
    On,
    Seen(String),
    Skip(String),
    /// Clear topic decisions without changing the on/off setting.
    Reset,
}

pub(crate) fn valid_key(key: &str) -> bool {
    (1..=128).contains(&key.len())
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_:./".contains(&b))
}

pub(crate) fn load(db: &Connection, student: &StudentId) -> DbResult<Discovery> {
    let off = db
        .query_row(
            "SELECT discovery_off FROM portable_profiles WHERE student_id=?",
            [&student.0],
            |row| row.get(0),
        )
        .optional()?
        .ok_or(StoreError::NotFound)?;
    let mut value = Discovery {
        off,
        ..Default::default()
    };
    let mut stmt = db.prepare_cached(
        "SELECT topic,skipped FROM discovery_choices WHERE student_id=? ORDER BY topic",
    )?;
    let mut rows = stmt.query([&student.0])?;
    while let Some(row) = rows.next()? {
        let topic: String = row.get(0)?;
        if !valid_key(&topic) {
            return Err(StoreError::Corrupt.into());
        }
        if row.get(1)? {
            value.skipped.push(topic);
        } else {
            value.seen.push(topic);
        }
    }
    Ok(value)
}

pub(crate) fn save(db: &Connection, student: &StudentId, decision: Decision) -> DbResult<()> {
    match decision {
        Decision::Off | Decision::On => {
            db.execute(
                "UPDATE portable_profiles SET discovery_off=? WHERE student_id=?",
                params![matches!(decision, Decision::Off), student.0],
            )?;
        }
        Decision::Reset => {
            db.execute(
                "DELETE FROM discovery_choices WHERE student_id=?",
                [&student.0],
            )?;
        }
        Decision::Skip(ref key) | Decision::Seen(ref key) => {
            if !valid_key(key) {
                return Err(StoreError::Invalid.into());
            }
            db.execute(
                "INSERT INTO discovery_choices(student_id,topic,skipped) VALUES(?,?,?)
                ON CONFLICT(student_id,topic) DO UPDATE SET skipped=max(skipped,excluded.skipped)",
                params![student.0, key, matches!(decision, Decision::Skip(_))],
            )?;
        }
    }
    Ok(())
}

impl SqliteStore {
    pub async fn discovery(&self, student: StudentId) -> Result<Discovery, StoreError> {
        self.submit(Priority::Normal, move |db| load(db, &student))
            .await
    }

    pub async fn set_discovery(
        &self,
        student: StudentId,
        decision: Decision,
    ) -> Result<Discovery, StoreError> {
        self.submit(Priority::Normal, move |db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            crate::profiles::require_student(&tx, &student)?;
            save(&tx, &student, decision)?;
            let snapshot = load(&tx, &student)?;
            tx.commit()?;
            Ok(snapshot)
        })
        .await
    }
}
