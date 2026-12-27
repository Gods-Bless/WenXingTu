//! The preview contains a snapshot of the selected student's portable facts.
//! Only an unchanged target may commit. A single writer transaction merges
//! deletion markers first, then lineages, observations and their indexes.
use super::wire::{Change, MAX_ITEMS, Packet, Preferences, Record, Snapshot, Student, nickname};
use super::{ArchiveError, ImportPreview, ImportResult, ImportTarget, MAX_ARCHIVE_BYTES, Result};
use crate::{
    DbError,
    discovery::{self, Decision},
    memory, profiles,
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use wxt_domain::StudentId;
use wxt_engine::ledger::StoreError;

impl From<DbError> for ArchiveError {
    fn from(e: DbError) -> Self {
        match e.0 {
            StoreError::Conflict => Self::Conflict,
            other => Self::Storage(other),
        }
    }
}
impl From<rusqlite::Error> for ArchiveError {
    fn from(value: rusqlite::Error) -> Self {
        DbError::from(value).into()
    }
}

pub(super) fn snapshot(db: &Connection, id: &StudentId) -> Result<Snapshot> {
    if id.0.starts_with("system-") {
        return Err(StoreError::Invalid.into());
    }
    let p = profiles::load(db, id)?.ok_or(StoreError::NotFound)?;
    let uid = db.query_row(
        "SELECT uid FROM portable_profiles WHERE student_id=?",
        [&id.0],
        |r| r.get(0),
    )?;
    let preferences = db
        .query_row(
            "SELECT concise,allow_extensions FROM preferences WHERE student_id=?",
            [&id.0],
            |row| {
                Ok(Preferences {
                    brief: row.get(0)?,
                    allow_extension: row.get(1)?,
                })
            },
        )
        .optional()?
        .unwrap_or_default();
    let discovery = discovery::load(db, id)?;
    let mut tombs = db.prepare(
        "SELECT turn_id FROM memory_tombstones WHERE student_id=? ORDER BY turn_id LIMIT ?",
    )?;
    let deletions = tombs
        .query_map(params![id.0, MAX_ITEMS + 1], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if deletions.len() > MAX_ITEMS {
        return Err(ArchiveError::TooLarge);
    }
    let mut sources=db.prepare(
        "SELECT id,turn_id,branch,branch_position,version,question,answer,displayed_bytes,prior_hint,
            quoted,created_at,revision FROM learning_sources WHERE student_id=? ORDER BY created_at,id LIMIT ?")?;
    let mut lineage =
        db.prepare("SELECT revision,uid FROM turn_lineage WHERE record_id=? ORDER BY revision")?;
    let mut rows = sources.query(params![id.0, MAX_ITEMS + 1])?;
    let mut records = Vec::new();
    let mut volume = 0usize;
    while let Some(r) = rows.next()? {
        let changes = lineage
            .query_map([r.get::<_, i64>(0)?], |row| {
                Ok(Change {
                    revision: row.get(0)?,
                    uid: row.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let record = Record {
            turn_id: r.get(1)?,
            branch: r.get(2)?,
            branch_position: r.get(3)?,
            version: r.get(4)?,
            question: r.get(5)?,
            answer: r.get(6)?,
            displayed_bytes: r.get(7)?,
            prior_hint: r.get(8)?,
            quoted: r.get(9)?,
            created_at: r.get(10)?,
            revision: r.get(11)?,
            lineage: changes,
            evidence: Vec::new(),
        };
        volume += record.question.len() + record.answer.len() + record.lineage.len() * 32;
        if volume > MAX_ARCHIVE_BYTES || records.len() >= MAX_ITEMS {
            return Err(ArchiveError::TooLarge);
        }
        records.push(record);
    }
    Ok(Snapshot {
        student: Student {
            uid,
            nickname: p.nickname,
            grade: p.grade,
            language: p.language,
        },
        preferences,
        discovery,
        records,
        deletions,
    })
}

pub(super) struct Plan {
    nickname: String,
    insert: Vec<usize>,
    update: Vec<usize>,
    deleted: usize,
    unchanged: usize,
    skipped: usize,
}

fn plan(current: Option<&Snapshot>, packet: &Packet, nickname: String) -> Result<Plan> {
    let mut p = Plan {
        nickname,
        insert: vec![],
        update: vec![],
        deleted: 0,
        unchanged: 0,
        skipped: 0,
    };
    let mut deleted: BTreeSet<_> = packet.deletions.iter().collect();
    let mut local = BTreeMap::new();
    let mut occupied = BTreeMap::new();
    let mut versions = BTreeMap::new();
    if let Some(previous) = current {
        deleted.extend(&previous.deletions);
        for record in &previous.records {
            if deleted.contains(&record.turn_id) {
                p.deleted += 1;
                continue;
            }
            if !record.version.is_empty() {
                versions.insert(&record.version, &record.turn_id);
            }
            local.insert(&record.turn_id, record);
            occupied.insert((&record.branch, record.branch_position), &record.turn_id);
        }
    }
    for (i, record) in packet.records.iter().enumerate() {
        if deleted.contains(&record.turn_id) {
            p.skipped += 1;
            continue;
        }
        if versions
            .get(&record.version)
            .is_some_and(|owner| **owner != record.turn_id)
            || occupied
                .get(&(&record.branch, record.branch_position))
                .is_some_and(|owner| **owner != record.turn_id)
        {
            return Err(ArchiveError::Conflict);
        }
        match local.get(&record.turn_id) {
            None => p.insert.push(i),
            Some(old) if old.revision > record.revision && old.descends_from(record) => {
                p.skipped += 1
            }
            Some(old) if record.descends_from(old) => {
                if old.revision == record.revision {
                    p.unchanged += 1;
                } else {
                    p.update.push(i);
                }
            }
            Some(_) => return Err(ArchiveError::Conflict),
        }
    }
    if local.len() + p.insert.len() > MAX_ITEMS || deleted.len() > MAX_ITEMS {
        return Err(ArchiveError::TooLarge);
    }
    Ok(p)
}

// A revision marker can be reused only by its existing student, source and
// revision. Report a collision before confirmation, even if that source would
// be deleted in this same operation.
fn check_lineage(db: &Connection, packet: &Packet, plan: &Plan) -> Result<()> {
    let mut other = db.prepare_cached(
        "SELECT 1 FROM turn_lineage l
        JOIN learning_sources s ON s.id=l.record_id
        JOIN portable_profiles p ON p.student_id=s.student_id
        WHERE l.uid=?1 AND (p.uid<>?2 OR s.turn_id<>?3 OR l.revision<>?4)",
    )?;
    for &i in plan.insert.iter().chain(&plan.update) {
        let r = &packet.records[i];
        for change in &r.lineage {
            if other.exists(params![
                change.uid,
                packet.student.uid,
                r.turn_id,
                change.revision
            ])? {
                return Err(ArchiveError::Conflict);
            }
        }
    }
    Ok(())
}

fn new_name<'a>(db: &Connection, target: &'a ImportTarget, packet: &'a Packet) -> Result<&'a str> {
    if db
        .prepare("SELECT 1 FROM portable_profiles WHERE uid=?")?
        .exists([&packet.student.uid])?
    {
        return Err(ArchiveError::DuplicateIdentity);
    }
    let name = match target {
        ImportTarget::NewAs(name) => name,
        _ => &packet.student.nickname,
    };
    if !nickname(name)
        || db
            .prepare(
                "SELECT 1 FROM student_profiles
        WHERE nickname=? AND student_id NOT LIKE 'system-%'",
            )?
            .exists([name])?
    {
        return Err(ArchiveError::NameConflict);
    }
    Ok(name)
}

/// A fresh merge plan has no current evidence yet. Only prepare_import
/// may turn it into an ImportPreview accepted by apply.
pub(super) struct Staged(ImportPreview);

pub(super) fn preview(
    db: &Connection,
    store: Arc<()>,
    target: ImportTarget,
    packet: Packet,
) -> Result<Staged> {
    let (previous, name) = match &target {
        ImportTarget::Existing(id) => {
            let s = snapshot(db, id)?;
            if s.student.uid != packet.student.uid {
                return Err(ArchiveError::WrongStudent);
            }
            let name = s.student.nickname.clone();
            (Some(s), name)
        }
        _ => (None, new_name(db, &target, &packet)?.to_owned()),
    };
    let plan = plan(previous.as_ref(), &packet, name)?;
    check_lineage(db, &packet, &plan)?;
    Ok(Staged(ImportPreview {
        nickname: plan.nickname.clone(),
        student_uid: packet.student.uid.clone(),
        incoming: packet.records.len(),
        added: plan.insert.len(),
        updated: plan.update.len(),
        deleted: plan.deleted,
        unchanged: plan.unchanged,
        skipped: plan.skipped,
        fresh: previous.is_none(),
        preferences_changed: previous.is_none()
            && (packet.preferences != Preferences::default()
                || packet.discovery != discovery::Discovery::default()),
        replay: packet.replay,
        exported_at: packet.exported_at,
        store,
        target,
        previous,
        packet,
        plan,
    }))
}

/// The format must remain portable after merging. A previous package might
/// also grow during import when a newer extractor derives additional facts.
/// Account for JSON escaping, all evidence, and a full-width UTC timestamp.
pub(super) fn prepare_import(Staged(mut preview): Staged, limit: usize) -> Result<ImportPreview> {
    let ImportPreview {
        previous,
        packet,
        plan,
        ..
    } = &mut preview;
    let mut deleted: BTreeSet<_> = packet.deletions.iter().collect();
    let updated: BTreeSet<_> = plan
        .update
        .iter()
        .map(|&i| &packet.records[i].turn_id)
        .collect();
    let mut records = Vec::new();
    let (student, preferences, discovery) = if let Some(old) = previous {
        deleted.extend(&old.deletions);
        records.extend(
            old.records
                .iter()
                .filter(|r| !deleted.contains(&r.turn_id) && !updated.contains(&r.turn_id))
                .cloned(),
        );
        (&old.student, &old.preferences, &old.discovery)
    } else {
        (&packet.student, &packet.preferences, &packet.discovery)
    };
    let kept = records.len();
    let changes = plan.insert.iter().chain(&plan.update);
    records.extend(changes.clone().map(|&i| packet.records[i].clone()));
    let mut student = student.clone();
    student.nickname.clone_from(&plan.nickname);
    let merged = Snapshot {
        student,
        preferences: preferences.clone(),
        discovery: discovery.clone(),
        records,
        deletions: deleted.into_iter().cloned().collect(),
    };
    let (bytes, rebuilt) = super::wire::rebuild(merged, packet.replay, 253_402_300_799)?;
    if bytes.len() > limit {
        return Err(ArchiveError::TooLarge);
    }
    // Ignore the unchanged local prefix. Attach regenerated evidence only
    // to the new or updated records selected by the merge plan.
    let mut incoming = rebuilt.into_iter().skip(kept);
    for &i in changes {
        let row = incoming.next().ok_or(ArchiveError::Invalid)?;
        if row.turn_id != packet.records[i].turn_id {
            return Err(ArchiveError::Invalid);
        }
        packet.records[i].evidence = row.evidence;
    }
    Ok(preview)
}

fn insert_student(tx: &Connection, packet: &Packet, nickname: &str) -> Result<StudentId> {
    let local: String =
        tx.query_row("SELECT 'import-'||lower(hex(randomblob(16)))", [], |row| {
            row.get(0)
        })?;
    let student = StudentId(local);
    tx.execute(
        "INSERT INTO student_profiles(student_id,nickname,grade,language,version)
        VALUES(?,?,?,?,1)",
        params![
            student.0,
            nickname,
            packet.student.grade,
            packet.student.language
        ],
    )?;
    tx.execute(
        "UPDATE portable_profiles SET uid=?,discovery_off=? WHERE student_id=?",
        params![packet.student.uid, packet.discovery.off, student.0],
    )?;
    let pref = &packet.preferences;
    tx.execute(
        "INSERT INTO preferences(student_id,concise,allow_extensions) VALUES(?,?,?)",
        params![student.0, pref.brief, pref.allow_extension],
    )?;
    for key in &packet.discovery.seen {
        discovery::save(tx, &student, Decision::Seen(key.clone()))?;
    }
    for key in &packet.discovery.skipped {
        discovery::save(tx, &student, Decision::Skip(key.clone()))?;
    }
    Ok(student)
}

fn merge_record(tx: &Connection, student: &StudentId, r: &Record, update: bool) -> Result<()> {
    let id: i64 = if update {
        let id = tx.query_row(
            "UPDATE learning_sources
                SET revision=?,question=?,answer=?,version=?,displayed_bytes=?,quoted=?
                WHERE student_id=? AND turn_id=? RETURNING id",
            params![
                r.revision,
                r.question,
                r.answer,
                r.version,
                r.displayed_bytes,
                r.quoted,
                student.0,
                r.turn_id
            ],
            |row| row.get(0),
        )?;
        tx.execute("DELETE FROM learning_jobs WHERE record_id=?", [id])?;
        tx.execute("DELETE FROM learning_events WHERE record_id=?", [id])?;
        id
    } else {
        let inserted=tx.execute("INSERT INTO learning_sources(student_id,generation,turn_id,branch,
            branch_position,version,question,answer,displayed_bytes,prior_hint,quoted,created_at,revision)
            SELECT ?1,generation,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12 FROM memory_permissions
            WHERE student_id=?1",
            params![student.0,r.turn_id,r.branch,r.branch_position,r.version,r.question,r.answer,
                    r.displayed_bytes,r.prior_hint,r.quoted,r.created_at,r.revision])?;
        if inserted != 1 {
            return Err(ArchiveError::Storage(StoreError::Corrupt));
        }
        tx.last_insert_rowid()
    };
    tx.execute("DELETE FROM turn_lineage WHERE record_id=?", [id])?;
    let mut stmt =
        tx.prepare_cached("INSERT INTO turn_lineage(record_id,revision,uid) VALUES(?,?,?)")?;
    for change in &r.lineage {
        stmt.execute(params![id, change.revision, change.uid])?;
    }
    memory::persist_event(tx, id, r.revision, &r.evidence)?;
    Ok(())
}

pub(super) fn apply(db: &mut Connection, preview: ImportPreview) -> Result<ImportResult> {
    let ImportPreview {
        target,
        previous,
        packet,
        plan,
        ..
    } = preview;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    check_lineage(&tx, &packet, &plan)?;
    let owner = match &target {
        ImportTarget::Existing(id) => {
            if previous.as_ref() != Some(&snapshot(&tx, id)?) {
                return Err(ArchiveError::Stale);
            }
            id.clone()
        }
        _ => {
            let name = new_name(&tx, &target, &packet)?;
            insert_student(&tx, &packet, name)?
        }
    };
    // Import is an explicit transition back to private mode. Do this in
    // storage too: SDK callers need not run the CLI's session cleanup.
    tx.execute(
        "UPDATE memory_permissions SET active=0 WHERE student_id=? AND active=1",
        [&owner.0],
    )?;
    for turn in &packet.deletions {
        tx.execute(
            "INSERT INTO memory_tombstones(student_id,turn_id) VALUES(?,?)
            ON CONFLICT(student_id,turn_id) DO NOTHING",
            params![owner.0, turn],
        )?;
        tx.execute(
            "DELETE FROM learning_sources WHERE student_id=? AND turn_id=?",
            params![owner.0, turn],
        )?;
    }
    if !plan.insert.is_empty() {
        tx.execute(
            "INSERT INTO memory_permissions(student_id,generation,active) VALUES(?,1,0)
            ON CONFLICT(student_id) DO NOTHING",
            [&owner.0],
        )?;
    }
    for &i in &plan.update {
        merge_record(&tx, &owner, &packet.records[i], true)?;
    }
    for &i in &plan.insert {
        merge_record(&tx, &owner, &packet.records[i], false)?;
    }
    tx.commit()?;
    if plan.deleted > 0 || !plan.update.is_empty() {
        memory::after_removal(db);
    }
    Ok(ImportResult {
        student: owner,
        nickname: plan.nickname,
        added: plan.insert.len(),
        updated: plan.update.len(),
        deleted: plan.deleted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::wire::{decode, encode};

    fn snapshot_with(id: i64) -> Snapshot {
        Snapshot {
            student: Student {
                uid: format!("{:032x}", 123),
                nickname: "小禾".into(),
                grade: 6,
                language: "zh".into(),
            },
            preferences: Preferences::default(),
            discovery: discovery::Discovery::default(),
            deletions: vec![],
            records: vec![Record {
                turn_id: format!("t-{id}"),
                branch: "main".into(),
                branch_position: id,
                version: format!("a-{id}"),
                question: "水珠？".into(),
                answer: "\"".repeat(256),
                displayed_bytes: 256,
                prior_hint: false,
                quoted: false,
                created_at: id,
                revision: 1,
                lineage: vec![Change {
                    revision: 1,
                    uid: format!("{id:032x}"),
                }],
                evidence: vec![],
            }],
        }
    }

    #[test]
    fn two_individually_valid_archives_must_still_fit_after_escaping_and_merging() {
        let dir = tempfile::tempdir().unwrap();
        let (mut db, _lock) = crate::schema::open(dir.path()).unwrap();
        let first = encode(snapshot_with(1), false, 253_402_300_799).unwrap();
        let target = ImportTarget::New;
        let initial = preview(&db, Arc::new(()), target, decode(&first).unwrap()).unwrap();
        let accepted = apply(&mut db, prepare_import(initial, MAX_ARCHIVE_BYTES).unwrap()).unwrap();
        for with_delete in [false, true] {
            let mut second = snapshot_with(2);
            if with_delete {
                second.deletions.push("t-1".into());
            }
            let bytes = encode(second, false, 253_402_300_799).unwrap();
            let limit = first.len().max(bytes.len());
            let p = preview(
                &db,
                Arc::new(()),
                ImportTarget::Existing(accepted.student.clone()),
                decode(&bytes).unwrap(),
            )
            .unwrap();
            if with_delete {
                assert!(prepare_import(p, limit).is_ok());
            } else {
                assert!(matches!(
                    prepare_import(p, limit),
                    Err(ArchiveError::TooLarge)
                ));
            }
        }
    }
}
