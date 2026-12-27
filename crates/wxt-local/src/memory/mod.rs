//! Opt-in local records. Only the host that has confirmed the entire visible
//! answer may construct a ConfirmedTurn. Saving a transcript and resuming
//! it in another model request are separate decisions made by the student.
mod extraction;
pub(crate) use extraction::{ReviewCache, persist_event, recover};

use super::{DbResult, Priority, SqliteStore, profiles::require_student};
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use std::{
    fmt,
    sync::{Arc, LazyLock},
};
use wxt_domain::StudentId;
use wxt_engine::{
    ledger::StoreError,
    teaching::{TeachingPolicy, local_reply},
};

#[derive(Clone)]
pub struct Grant {
    store: Arc<()>,
    student: StudentId,
    generation: i64,
}

/// Host-supplied identifiers are opaque and must never encode the question.
#[derive(Clone)]
pub struct ConfirmedTurn {
    pub turn_id: String,
    pub branch: String,
    pub version: String,
    pub question: String,
    pub answer: String,
    pub prior_hint: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Record {
    pub id: i64,
    /// Original one-based position. Gaps after deletion must not renumber references.
    pub branch_position: i64,
    pub turn_id: String,
    pub branch: String,
    /// An empty answer and version indicate a replaced student statement.
    pub version: String,
    pub question: String,
    pub answer: String,
    pub prior_hint: bool,
    pub quoted: bool,
    pub created_at: i64,
    pub revision: i64,
    generation: i64,
}

impl Record {
    /// Check both speakers against the running application's policy before
    /// showing any historical text. A corrected question has no old answer.
    /// Resuming for the model also requires checking multi-turn context.
    pub fn displayable(&self) -> bool {
        static POLICY: LazyLock<Option<TeachingPolicy>> =
            LazyLock::new(|| TeachingPolicy::bundled().ok());
        let Some(policy) = POLICY.as_ref() else {
            return false;
        };
        valid_text(&self.question)
            && local_reply(&self.question).is_none()
            && (self.answer.is_empty() || policy.review(&self.answer).is_ok())
    }
}

impl fmt::Debug for Record {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Record")
            .field("id", &self.id)
            .field("revision", &self.revision)
            .finish_non_exhaustive()
    }
}

pub enum Correction {
    Quoted,
    Replace(String),
}

fn safe(text: &str, limit: usize) -> bool {
    let prohibited = |c: char| {
        (c.is_control() && !matches!(c, '\n' | '\t'))
            || matches!(
                c,
                '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' |
                '\u{2060}'..='\u{2069}' | '\u{feff}'
            )
    };
    text.len() <= limit && !text.trim().is_empty() && !text.chars().any(prohibited)
}

pub(crate) fn valid_id(id: &str) -> bool {
    (1..=256).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_:.".contains(&b))
}

pub(crate) fn valid_text(text: &str) -> bool {
    safe(text, 64 * 1024)
}

// All history queries use the same projection and student restriction.
const SELECT: &str = "SELECT s.id,s.turn_id,s.branch,s.version,s.question,s.answer,s.prior_hint,
    s.quoted,s.created_at,s.revision,s.generation,s.branch_position FROM learning_sources s WHERE s.student_id=?1";

fn decode(row: &Row<'_>) -> DbResult<Record> {
    let source = Record {
        id: row.get(0)?,
        turn_id: row.get(1)?,
        branch: row.get(2)?,
        version: row.get(3)?,
        question: row.get(4)?,
        answer: row.get(5)?,
        prior_hint: row.get(6)?,
        quoted: row.get(7)?,
        created_at: row.get(8)?,
        revision: row.get(9)?,
        generation: row.get(10)?,
        branch_position: row.get(11)?,
    };
    if !valid_id(&source.turn_id)
        || !safe(&source.branch, 256)
        || !valid_text(&source.question)
        || !(valid_id(&source.version) && valid_text(&source.answer)
            || source.revision > 1 && source.version.is_empty() && source.answer.is_empty())
    {
        return Err(StoreError::Corrupt.into());
    }
    Ok(source)
}

fn lookup(db: &Connection, student: &StudentId, id: i64) -> DbResult<Record> {
    let mut query = db.prepare_cached(&format!("{SELECT} AND s.id=?2"))?;
    let mut rows = query.query(params![student.0, id])?;
    decode(rows.next()?.ok_or(StoreError::NotFound)?)
}

fn list(
    db: &Connection,
    student: &StudentId,
    limit: usize,
    end: Option<i64>,
) -> DbResult<Vec<Record>> {
    if !(1..=128).contains(&limit) {
        return Err(StoreError::Invalid.into());
    }
    require_student(db, student)?;
    let last = end.map(|id| lookup(db, student, id)).transpose()?;
    let ordering = if last.is_some() {
        "AND s.branch_position<=?2 AND s.branch=?3 ORDER BY s.branch_position DESC LIMIT ?4"
    } else {
        "ORDER BY s.created_at DESC, s.id DESC LIMIT ?2"
    };
    let mut query = db.prepare_cached(&format!("{SELECT} {ordering}"))?;
    let mut rows = if let Some(record) = &last {
        query.query(params![
            student.0,
            record.branch_position,
            record.branch,
            limit
        ])?
    } else {
        query.query(params![student.0, limit])?
    };
    let mut records = Vec::new();
    while let Some(row) = rows.next()? {
        records.push(decode(row)?);
    }
    if end.is_some() {
        records.reverse();
    }
    Ok(records)
}

fn enqueue(db: &Connection, id: i64) -> DbResult<()> {
    db.execute(
        "INSERT INTO learning_jobs(record_id,generation,revision)
            SELECT id,generation,revision FROM learning_sources WHERE id=?1
            ON CONFLICT(record_id) DO UPDATE SET revision=excluded.revision",
        [id],
    )?;
    Ok(())
}

// The logical deletion has committed before checkpointing. A pinned external
// reader may prevent truncation. Never misreport a committed deletion as failed.
pub(crate) fn after_removal(db: &Connection) {
    let _ = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
}

fn insert_turn(db: &mut Connection, grant: &Grant, turn: &ConfirmedTurn) -> DbResult<i64> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let permitted = tx
        .prepare_cached(
            "SELECT 1 FROM memory_permissions
         WHERE student_id=?1 AND generation=?2 AND active=1 AND NOT EXISTS(
             SELECT 1 FROM memory_tombstones WHERE student_id=?1 AND turn_id=?3
         )",
        )?
        .exists(params![grant.student.0, grant.generation, turn.turn_id])?;
    if !permitted {
        return Err(StoreError::Conflict.into());
    }
    let previous = tx
        .query_row(
            "SELECT id FROM learning_sources WHERE student_id=? AND turn_id=?",
            params![grant.student.0, turn.turn_id],
            |r| r.get::<_, i64>(0),
        )
        .optional()?;
    if let Some(id) = previous {
        let old = lookup(&tx, &grant.student, id)?;
        if old.revision == 1
            && old.generation == grant.generation
            && old.branch == turn.branch
            && old.version == turn.version
            && old.question == turn.question
            && old.answer == turn.answer
            && old.prior_hint == turn.prior_hint
        {
            return Ok(id);
        }
        return Err(StoreError::Conflict.into());
    }
    // The exchange format binds each nonempty answer version to one
    // turn within a profile. Reject ambiguity here, not on the next export.
    if tx
        .prepare_cached("SELECT 1 FROM learning_sources WHERE student_id=? AND version=?")?
        .exists(params![grant.student.0, turn.version])?
    {
        return Err(StoreError::Conflict.into());
    }
    tx.execute(
        "INSERT INTO learning_sources(student_id,generation,turn_id,branch,version,
            question,answer,displayed_bytes,prior_hint,branch_position)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,
            (SELECT coalesce(max(branch_position),0)+1 FROM learning_sources
             WHERE student_id=?1 AND branch=?4))",
        params![
            grant.student.0,
            grant.generation,
            turn.turn_id,
            turn.branch,
            turn.version,
            turn.question,
            turn.answer,
            turn.answer.len(),
            turn.prior_hint
        ],
    )?;
    let id = tx.last_insert_rowid();
    enqueue(&tx, id)?;
    tx.commit()?;
    Ok(id)
}

impl SqliteStore {
    /// A grant is scoped to this open store, profile and authorization epoch.
    /// Re-enabling recording supersedes all outstanding grants for that profile.
    pub async fn begin_memory(&self, student: StudentId) -> Result<Grant, StoreError> {
        let store = self.identity.clone();
        self.submit(Priority::Normal, move |conn| {
            require_student(conn, &student)?;
            let generation = conn.query_row(
                "INSERT INTO memory_permissions(student_id,generation,active) VALUES(?1,1,1)
                 ON CONFLICT(student_id) DO UPDATE SET generation=generation+1,active=1
                 RETURNING generation",
                [&student.0],
                |row| row.get(0),
            )?;
            Ok(Grant {
                store,
                student,
                generation,
            })
        })
        .await
    }

    /// Stops future writes, including queued jobs trying to save another
    /// turn. Previously saved sources remain explicitly authorized for local
    /// viewing and projection until the student deletes them.
    pub async fn end_memory(&self, grant: &Grant) -> Result<(), StoreError> {
        self.check_store(grant)?;
        let grant = grant.clone();
        self.submit(Priority::Finalize, move |conn| {
            conn.execute(
                "UPDATE memory_permissions SET active=0
                WHERE student_id=? AND generation=?",
                params![grant.student.0, grant.generation],
            )?;
            Ok(())
        })
        .await
    }

    fn check_store(&self, grant: &Grant) -> Result<(), StoreError> {
        if !Arc::ptr_eq(&grant.store, &self.identity) {
            return Err(StoreError::Conflict);
        }
        Ok(())
    }

    /// Persist the exact display receipt and durable extraction job together.
    /// Duplicating an identical delivery returns the original record number.
    pub async fn record_turn(&self, grant: &Grant, turn: ConfirmedTurn) -> Result<i64, StoreError> {
        self.check_store(grant)?;
        if !valid_id(&turn.turn_id)
            || !valid_id(&turn.version)
            || !valid_id(&turn.branch)
            || !valid_text(&turn.question)
            || !valid_text(&turn.answer)
        {
            return Err(StoreError::Invalid);
        }
        let grant = grant.clone();
        self.submit(Priority::Normal, move |db| insert_turn(db, &grant, &turn))
            .await
    }

    pub async fn history(
        &self,
        student: StudentId,
        limit: usize,
    ) -> Result<Vec<Record>, StoreError> {
        self.submit(Priority::Normal, move |db| list(db, &student, limit, None))
            .await
    }

    pub async fn record(&self, student: StudentId, id: i64) -> Result<Record, StoreError> {
        self.submit(Priority::Normal, move |db| lookup(db, &student, id))
            .await
    }

    /// Return the same branch up to and including the selected record. The
    /// host filters out edited statements without a corresponding answer.
    pub async fn resume(
        &self,
        student: StudentId,
        id: i64,
        limit: usize,
    ) -> Result<Vec<Record>, StoreError> {
        self.submit(Priority::Normal, move |db| {
            list(db, &student, limit, Some(id))
        })
        .await
    }

    pub async fn count_records(&self, student: StudentId) -> Result<usize, StoreError> {
        self.submit(Priority::Normal, move |db| {
            require_student(db, &student)?;
            Ok(db.query_row(
                "SELECT count(*) FROM learning_sources WHERE student_id=?",
                [&student.0],
                |r| r.get(0),
            )?)
        })
        .await
    }

    /// Invalidate old contributions in the same commit that changes the
    /// source. A duplicate edit of the current value is harmless. A delayed
    /// edit based on another revision must never restore superseded text.
    pub async fn correct(
        &self,
        student: StudentId,
        id: i64,
        expected_revision: i64,
        edit: Correction,
    ) -> Result<(), StoreError> {
        self.submit(Priority::Finalize, move |db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let old = lookup(&tx, &student, id)?;
            if expected_revision <= 0 {
                return Err(StoreError::Invalid.into());
            }
            if expected_revision > old.revision {
                return Err(StoreError::Conflict.into());
            }
            let unchanged = match &edit {
                Correction::Quoted => old.quoted,
                Correction::Replace(text) => *text == old.question,
            };
            if unchanged {
                return Ok(());
            }
            // The comparison and write are protected by this IMMEDIATE
            // transaction; no other correction can slip between them.
            if expected_revision != old.revision {
                return Err(StoreError::Conflict.into());
            }
            match edit {
                Correction::Quoted => {
                    tx.execute(
                        "UPDATE learning_sources SET quoted=1,revision=revision+1 WHERE id=?",
                        [id],
                    )?;
                }
                Correction::Replace(question) => {
                    if !valid_text(&question) {
                        return Err(StoreError::Invalid.into());
                    }
                    tx.execute(
                        "UPDATE learning_sources SET question=?,answer='',version='',
                        displayed_bytes=0,revision=revision+1 WHERE id=?",
                        params![question, id],
                    )?;
                }
            }
            tx.execute("DELETE FROM learning_events WHERE record_id=?", [id])?;
            enqueue(&tx, id)?;
            tx.commit()?;
            after_removal(db);
            Ok(())
        })
        .await
    }

    /// Remove one or all sources after the host's confirmation prompt.
    /// A repeated deletion is harmless; other students' records are invisible.
    /// A successful removal also ends the current recording authorization.
    pub async fn forget(&self, student: StudentId, id: Option<i64>) -> Result<usize, StoreError> {
        self.submit(Priority::Finalize, move |db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            require_student(&tx, &student)?;
            tx.execute(
                "INSERT INTO memory_tombstones(student_id,turn_id)
                SELECT student_id,turn_id FROM learning_sources
                WHERE student_id=?1 AND (?2 IS NULL OR id=?2)",
                params![student.0, id],
            )?;
            let n = tx.execute(
                "DELETE FROM learning_sources WHERE student_id=?1 AND (?2 IS NULL OR id=?2)",
                params![student.0, id],
            )?;
            if id.is_none() {
                tx.execute(
                    "DELETE FROM discovery_choices WHERE student_id=?",
                    [&student.0],
                )?;
            }
            if n > 0 || id.is_none() {
                tx.execute(
                    "UPDATE memory_permissions SET active=0 WHERE student_id=?",
                    [student.0],
                )?;
            }
            tx.commit()?;
            after_removal(db);
            Ok(n)
        })
        .await
    }
}
