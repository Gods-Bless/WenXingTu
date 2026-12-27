//! Durable local extraction. A background notification is only a wake-up:
//! the existence of a matching job, source grant and revision authorizes a
//! commit. Derived data never re-enters the extractor as student speech.
use super::{Record, SELECT, decode, lookup};
use crate::{DbResult, Priority, SqliteStore, profiles::require_student};
use rusqlite::{Connection, TransactionBehavior, params};
use wxt_domain::StudentId;
use wxt_engine::ledger::StoreError;
use wxt_learning::{
    CATALOG_VERSION, EXTRACTOR_VERSION, Evidence, Kind, PROJECTOR_VERSION, Source, Support,
    extract, mark_quoted,
};

pub(crate) fn recover(tx: &rusqlite::Transaction<'_>) -> DbResult<()> {
    // Never replace observations made by a newer application when opening
    // the same storage schema from an older build.
    let future_events = tx
        .prepare("SELECT 1 FROM learning_events WHERE extractor>? OR catalog>?")?
        .exists(params![EXTRACTOR_VERSION, CATALOG_VERSION])?;
    let future_view = tx
        .prepare("SELECT 1 FROM learning_evidence WHERE projector>?")?
        .exists([PROJECTOR_VERSION])?;
    if future_events || future_view {
        return Err(StoreError::Incompatible.into());
    }
    // A committed deletion removes the source in the same transaction.
    // Conflicting rows indicate inconsistent storage. Preserve both for
    // recovery, but never requeue, display or export the deleted turn.
    if tx
        .prepare(
            "SELECT 1 FROM memory_tombstones t JOIN learning_sources s
            ON s.student_id=t.student_id AND s.turn_id=t.turn_id",
        )?
        .exists([])?
    {
        return Err(StoreError::Corrupt.into());
    }
    tx.execute("UPDATE memory_permissions SET active=0 WHERE active<>0", [])?;
    // An extractor or catalog upgrade invalidates a contribution. Reprocess
    // the authorized source once instead of adding evidence to the old result.
    // Repair missing or stale work only from surviving authorized sources.
    tx.execute(
        "INSERT INTO learning_jobs(record_id,generation,revision)
         SELECT s.id,s.generation,s.revision FROM learning_sources s
         LEFT JOIN learning_events e ON s.id=e.record_id
         LEFT JOIN learning_jobs j ON s.id=j.record_id
         WHERE (e.record_id IS NULL AND j.record_id IS NULL)
            OR j.generation<>s.generation OR j.revision<>s.revision
            OR e.extractor<>? OR e.catalog<>? OR e.revision<>s.revision
         ON CONFLICT(record_id) DO UPDATE SET generation=excluded.generation,revision=excluded.revision",
        params![EXTRACTOR_VERSION, CATALOG_VERSION],
    )?;
    tx.execute(
        "DELETE FROM learning_events WHERE record_id IN (SELECT record_id FROM learning_jobs)",
        [],
    )?;
    Ok(())
}

fn pending(db: &Connection, student: &StudentId, batch: usize) -> DbResult<Vec<Record>> {
    require_student(db, student)?;
    let mut stmt = db.prepare_cached(&format!(
        "{SELECT}
          AND s.id IN (SELECT record_id FROM learning_jobs) ORDER BY s.id LIMIT ?2"
    ))?;
    let mut rows = stmt.query(params![student.0, batch])?;
    let mut result = Vec::new();
    while let Some(row) = rows.next()? {
        result.push(decode(row)?);
    }
    Ok(result)
}

struct Observation {
    id: i64,
    generation: i64,
    revision: i64,
    evidence: Vec<Evidence>,
}

fn observe(record: Record) -> Observation {
    let mut evidence = extract(&record.question, &record.answer, record.prior_hint);
    if record.quoted {
        for item in &mut evidence {
            mark_quoted(item);
        }
    }
    Observation {
        id: record.id,
        generation: record.generation,
        revision: record.revision,
        evidence,
    }
}

fn validate(item: &Evidence) -> DbResult<()> {
    if !item.is_valid() {
        return Err(StoreError::Corrupt.into());
    }
    Ok(())
}

fn tags(item: &Evidence) -> (&'static str, &'static str) {
    let role = match item.source {
        Source::Student => "student",
        Source::Teacher => "teacher",
    };
    let kind = match item.kind {
        Kind::Concept => "concept",
        Kind::Relation => "relation",
    };
    (role, kind)
}

fn project_event(db: &Connection, id: i64, items: &[Evidence]) -> DbResult<()> {
    let mut insert = db.prepare_cached(
        "INSERT INTO learning_evidence(record_id, object_key, role, kind, projector, payload)
         VALUES(?,?,?,?,?,?)",
    )?;
    for item in items {
        validate(item)?;
        let (role, kind) = tags(item);
        let payload = serde_json::to_string(item).map_err(|_| StoreError::Invalid)?;
        insert.execute(params![
            id,
            item.key,
            role,
            kind,
            PROJECTOR_VERSION,
            payload
        ])?;
    }
    Ok(())
}

fn commit(
    db: &mut Connection,
    student: &StudentId,
    observations: Vec<Observation>,
) -> DbResult<usize> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut total = 0;
    for item in observations {
        // A revoked source is removed with its job. The original, persisted
        // per-record authorization remains valid after switching to private.
        let claimed = tx
            .prepare_cached(
                "DELETE FROM learning_jobs
            WHERE record_id=?1 AND generation=?2 AND revision=?3 AND EXISTS(
                SELECT 1 FROM learning_sources s
                WHERE s.id=?1 AND s.generation=?2 AND s.revision=?3 AND s.student_id=?4
            )",
            )?
            .execute(params![item.id, item.generation, item.revision, student.0])?;
        if claimed == 0 {
            continue;
        }
        persist_event(&tx, item.id, item.revision, &item.evidence)?;
        total += 1;
    }
    tx.commit()?;
    Ok(total)
}

pub(crate) fn persist_event(
    db: &Connection,
    id: i64,
    revision: i64,
    items: &[Evidence],
) -> DbResult<()> {
    let json = serde_json::to_string(items).map_err(|_| StoreError::Invalid)?;
    db.execute(
        "INSERT INTO learning_events(record_id,revision,extractor,catalog,observations,observed_count)
         VALUES(?,?,?,?,?,?)",
        params![id,revision,EXTRACTOR_VERSION,CATALOG_VERSION,json,items.len()],
    )?;
    project_event(db, id, items)
}

/// Store-local, in-memory only. Record ids are AUTOINCREMENT and never
/// shared between students. A correction always advances the revision.
/// Never cache text or trust visibility flags supplied by an importer.
pub(crate) type ReviewCache = std::collections::BTreeMap<i64, (i64, bool)>;

enum ReadStep {
    Check(Vec<Record>),
    Ready(Vec<(i64, Evidence)>),
}

/// A page contains at most 64 old exchanges and only on a cache miss.
/// Read metadata first so warm map reads never load the conversation.
fn read_step(
    db: &Connection,
    student: &StudentId,
    cache: &mut ReviewCache,
    after: i64,
) -> DbResult<ReadStep> {
    require_student(db, student)?;
    let mut query = db.prepare_cached(
        "SELECT s.id,s.revision FROM learning_sources s JOIN learning_events e ON e.record_id=s.id
         WHERE s.student_id=? AND s.id>? AND s.revision=e.revision AND e.observed_count>0
         ORDER BY s.id",
    )?;
    let mut rows = query.query(params![student.0, after])?;
    let mut batch = Vec::new();
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let revision: i64 = row.get(1)?;
        if !cache.get(&id).is_some_and(|(old, _)| *old == revision) {
            batch.push(lookup(db, student, id)?);
            if batch.len() == 64 {
                break;
            }
        }
    }
    if !batch.is_empty() {
        return Ok(ReadStep::Check(batch));
    }
    // Read the final evidence snapshot on this same writer job. If a
    // previously scanned row changed while a page was checked, fail closed.
    load_evidence(db, student, cache).map(ReadStep::Ready)
}

const CURRENT_EVENTS: &str =
    "SELECT s.id,s.revision,e.observations,e.observed_count,s.quoted,s.prior_hint
     FROM learning_sources s JOIN learning_events e ON e.record_id=s.id
     WHERE s.student_id=? AND e.revision=s.revision ORDER BY s.id";

fn event_items(row: &rusqlite::Row<'_>) -> DbResult<Vec<Evidence>> {
    let json: String = row.get(2)?;
    let items: Vec<Evidence> = serde_json::from_str(&json).map_err(|_| StoreError::Corrupt)?;
    let quoted: bool = row.get(4)?;
    let prompted: bool = row.get(5)?;
    if row.get::<_, usize>(3)? != items.len()
        || items.iter().any(|item| {
            item.source == Source::Student
                && ((quoted && item.support != Support::Quoted)
                    || (prompted && item.support == Support::Independent))
        })
    {
        return Err(StoreError::Corrupt.into());
    }
    Ok(items)
}

fn load_evidence(
    db: &Connection,
    student: &StudentId,
    cache: &mut ReviewCache,
) -> DbResult<Vec<(i64, Evidence)>> {
    // Compare two ordered cursors one event at a time. Counts alone cannot
    // detect a structurally valid projection promoting quotes to independent
    // speech. Never load a transcript for this consistency check.
    let mut events = db.prepare_cached(CURRENT_EVENTS)?;
    let mut sources = events.query([&student.0])?;
    let mut stmt = db.prepare_cached(
        "SELECT s.id,p.payload,p.object_key,p.role,p.kind,p.projector
         FROM learning_sources s JOIN learning_evidence p ON p.record_id=s.id
         WHERE s.student_id=? ORDER BY s.id,p.object_key,p.role",
    )?;
    let mut rows = stmt.query([&student.0])?;
    let mut items = Vec::new();
    let mut live = ReviewCache::new();
    while let Some(source) = sources.next()? {
        let id: i64 = source.get(0)?;
        let revision: i64 = source.get(1)?;
        let mut expected = event_items(source)?;
        if expected.is_empty() {
            continue;
        }
        let Some(&(_, allowed)) = cache.get(&id).filter(|(v, _)| *v == revision) else {
            return Err(StoreError::Busy.into());
        };
        live.insert(id, (revision, allowed));
        expected.sort_unstable_by(|a, b| (&a.key, a.source).cmp(&(&b.key, b.source)));
        for item in expected {
            let row = rows.next()?.ok_or(StoreError::Corrupt)?;
            let payload: String = row.get(1)?;
            let actual: Evidence =
                serde_json::from_str(&payload).map_err(|_| StoreError::Corrupt)?;
            validate(&item)?;
            let (role, kind) = tags(&item);
            if row.get::<_, i64>(0)? != id
                || row.get::<_, String>(2)? != item.key
                || row.get::<_, String>(3)? != role
                || row.get::<_, String>(4)? != kind
                || row.get::<_, u32>(5)? != PROJECTOR_VERSION
                || actual != item
            {
                return Err(StoreError::Corrupt.into());
            }
            if allowed {
                items.push((id, item));
            }
        }
    }
    if rows.next()?.is_some() {
        return Err(StoreError::Corrupt.into());
    }
    *cache = live;
    Ok(items)
}

impl SqliteStore {
    /// Run one bounded batch of local work. Multiple wake-ups serialize at
    /// the worker, not at the SQLite writer. Extraction uses no credentials.
    pub async fn drain_learning(
        &self,
        student: StudentId,
        batch: usize,
    ) -> Result<usize, StoreError> {
        if !(1..=64).contains(&batch) {
            return Err(StoreError::Invalid);
        }
        let _worker = self.learning_worker.lock().await;
        let who = student.clone();
        let records = self
            .submit(Priority::Normal, move |db| pending(db, &who, batch))
            .await?;
        if records.is_empty() {
            return Ok(0);
        }
        let output =
            tokio::task::spawn_blocking(move || records.into_iter().map(observe).collect())
                .await
                .map_err(|_| StoreError::Unavailable)?;
        self.submit(Priority::Normal, move |db| commit(db, &student, output))
            .await
    }

    /// Only current, displayable sources can support the map or discovery.
    /// Callers can drain outstanding extraction work before this snapshot.
    pub async fn evidence(&self, student: StudentId) -> Result<Vec<(i64, Evidence)>, StoreError> {
        let mut slot = self.reviewed.lock().await;
        let mut cache = std::mem::take(&mut *slot);
        let mut after = 0;
        loop {
            let who = student.clone();
            let (step, mut checked) = self
                .submit(Priority::Normal, move |db| {
                    let step = read_step(db, &who, &mut cache, after)?;
                    Ok((step, cache))
                })
                .await?;
            match step {
                ReadStep::Ready(items) => {
                    *slot = checked;
                    return Ok(items);
                }
                ReadStep::Check(batch) => {
                    // Do not make SQLite, model settlements, or the async
                    // executor wait on CPU-heavy checks during an upgrade.
                    (after, cache) = tokio::task::spawn_blocking(move || {
                        let mut last = after;
                        for record in batch {
                            checked.insert(record.id, (record.revision, record.displayable()));
                            last = record.id;
                        }
                        (last, checked)
                    })
                    .await
                    .map_err(|_| StoreError::Unavailable)?;
                }
            }
        }
    }

    /// Rebuild a student's projection from authorized events. This explicit
    /// repair is atomic, uses no transcript text and makes no remote calls.
    pub async fn rebuild(&self, student: StudentId) -> Result<usize, StoreError> {
        self.submit(Priority::Normal, move |db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            require_student(&tx, &student)?;
            tx.execute(
                "DELETE FROM learning_evidence WHERE record_id IN
                (SELECT id FROM learning_sources WHERE student_id=?)",
                [&student.0],
            )?;
            let count = {
                let mut query = tx.prepare(CURRENT_EVENTS)?;
                let mut rows = query.query([&student.0])?;
                let mut count = 0;
                while let Some(row) = rows.next()? {
                    let items = event_items(row)?;
                    project_event(&tx, row.get(0)?, &items)?;
                    count += 1;
                }
                count
            };
            tx.commit()?;
            Ok(count)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::{ConfirmedTurn, Correction};
    use tempfile::{TempDir, tempdir};
    use wxt_domain::StudentProfile;
    use wxt_engine::ledger::ProfileRepository;

    async fn ready() -> (TempDir, SqliteStore, i64) {
        let dir = tempdir().unwrap();
        let store = SqliteStore::open(dir.path()).unwrap();
        let profile = StudentProfile {
            id: "a".into(),
            nickname: "小禾".into(),
            grade: 6,
            language: "zh-CN".into(),
            version: 1,
        };
        store.save_profile(profile).await.unwrap();
        let grant = store.begin_memory("a".into()).await.unwrap();
        let id = store
            .record_turn(
                &grant,
                ConfirmedTurn {
                    turn_id: "t1".into(),
                    branch: "main".into(),
                    version: "v1".into(),
                    question: "为什么船能漂浮？".into(),
                    answer: "漂浮时，浮力等于重力。".into(),
                    prior_hint: false,
                },
            )
            .await
            .unwrap();
        (dir, store, id)
    }

    async fn inject(db: &SqliteStore, script: &'static str) {
        db.submit(Priority::Normal, move |db| {
            db.execute_batch(script)?;
            Ok(())
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn db20_failure_after_event_before_projection_keeps_exactly_one_durable_job() {
        let (dir, db, _) = ready().await;
        inject(
            &db,
            "CREATE TEMP TRIGGER stop_view BEFORE INSERT ON learning_evidence
            BEGIN SELECT RAISE(ABORT,'injected'); END;",
        )
        .await;
        assert_eq!(
            db.drain_learning("a".into(), 8).await,
            Err(StoreError::Conflict)
        );
        assert!(db.evidence("a".into()).await.unwrap().is_empty());
        db.shutdown().await.unwrap();

        // The temporary fault disappears on reopening. The persisted source
        // and job retry once, with neither an event nor a view half committed.
        let db = SqliteStore::open(dir.path()).unwrap();
        assert_eq!(db.drain_learning("a".into(), 8).await.unwrap(), 1);
        assert_eq!(db.drain_learning("a".into(), 8).await.unwrap(), 0);
        assert!(!db.evidence("a".into()).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn db21_rebuild_failure_mid_projection_leaves_old_view_intact() {
        let (_dir, db, _) = ready().await;
        db.drain_learning("a".into(), 8).await.unwrap();
        let before = db.evidence("a".into()).await.unwrap();
        assert!(before.len() > 1);
        inject(
            &db,
            "CREATE TEMP TRIGGER stop_midway AFTER INSERT ON learning_evidence
            WHEN (SELECT count(*) FROM learning_evidence)=2
            BEGIN SELECT RAISE(ABORT,'injected'); END;",
        )
        .await;
        assert_eq!(db.rebuild("a".into()).await, Err(StoreError::Conflict));
        assert_eq!(db.evidence("a".into()).await.unwrap(), before);
        inject(&db, "DROP TRIGGER stop_midway").await;
        assert_eq!(db.rebuild("a".into()).await.unwrap(), 1);
        assert_eq!(db.evidence("a".into()).await.unwrap(), before);
    }

    #[tokio::test]
    async fn db24_late_results_cannot_override_a_correction_or_restore_a_forgotten_source() {
        let (_dir, db, id) = ready().await;
        let old = db.record("a".into(), id).await.unwrap();
        let stale = observe(old);
        db.correct("a".into(), id, 1, Correction::Quoted)
            .await
            .unwrap();
        let applied = db
            .submit(Priority::Normal, move |db| {
                commit(db, &"a".into(), vec![stale])
            })
            .await
            .unwrap();
        assert_eq!(applied, 0);
        let source = db.record("a".into(), id).await.unwrap();
        let unauthorized = observe(source.clone());
        let applied = db
            .submit(Priority::Normal, move |db| {
                commit(db, &"b".into(), vec![unauthorized])
            })
            .await
            .unwrap();
        assert_eq!(applied, 0);
        let late = observe(source);
        assert_eq!(db.forget("a".into(), Some(id)).await.unwrap(), 1);
        let applied = db
            .submit(Priority::Normal, move |db| {
                commit(db, &"a".into(), vec![late])
            })
            .await
            .unwrap();
        assert_eq!(applied, 0);
        assert_eq!(db.drain_learning("a".into(), 8).await.unwrap(), 0);
        assert_eq!(db.rebuild("a".into()).await.unwrap(), 0);
        assert!(db.evidence("a".into()).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn failed_job_enqueue_rolls_back_the_confirmed_source_and_correction() {
        let (_dir, db, id) = ready().await;
        db.drain_learning("a".into(), 8).await.unwrap();
        let before = db.evidence("a".into()).await.unwrap();
        let source = db.record("a".into(), id).await.unwrap();
        inject(
            &db,
            "CREATE TEMP TRIGGER reject_job BEFORE INSERT ON learning_jobs
            BEGIN SELECT RAISE(ABORT,'injected'); END;",
        )
        .await;
        let grant = db.begin_memory("a".into()).await.unwrap();
        let turn = ConfirmedTurn {
            turn_id: "t2".into(),
            branch: "main".into(),
            version: "v2".into(),
            question: "为什么会有影子？".into(),
            answer: "光被挡住了。".into(),
            prior_hint: false,
        };
        assert!(db.record_turn(&grant, turn).await.is_err());
        assert_eq!(db.count_records("a".into()).await.unwrap(), 1);
        assert!(
            db.correct("a".into(), id, 1, Correction::Quoted)
                .await
                .is_err()
        );
        assert_eq!(db.record("a".into(), id).await.unwrap(), source);
        assert_eq!(db.evidence("a".into()).await.unwrap(), before);
    }
}
