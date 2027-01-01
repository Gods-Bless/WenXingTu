//! Strict, versioned wire model. This layer does not access storage or a model.
use super::{ArchiveError, MAX_ARCHIVE_BYTES, Result};
use crate::{
    discovery::{Discovery, valid_key},
    memory::{valid_id, valid_text},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use wxt_learning::{
    CATALOG_VERSION, EXTRACTOR_VERSION, Evidence, Kind, PROJECTOR_VERSION, definition_at, extract,
    extract_v1, extract_v2, extract_v3, mark_quoted,
};

pub(super) const MAX_ITEMS: usize = 10_000;
const FORMAT: &str = "wenxingtu.student";
const VERSION: u32 = 1;
type Extractor = fn(&str, &str, bool) -> Vec<Evidence>;

#[derive(PartialEq, Eq)]
pub(super) struct Snapshot {
    pub student: Student,
    pub preferences: Preferences,
    pub discovery: Discovery,
    pub records: Vec<Record>,
    pub deletions: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Packet {
    format: String,
    version: u32,
    generator: String,
    extractor_version: u32,
    catalog_version: u32,
    projector_version: u32,
    pub replay: bool,
    pub exported_at: i64,
    pub student: Student,
    pub preferences: Preferences,
    pub discovery: Discovery,
    branches: Vec<String>,
    pub records: Vec<Record>,
    knowledge: Vec<Object>,
    pub deletions: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Student {
    pub uid: String,
    pub nickname: String,
    pub grade: u8,
    pub language: String,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields)]
pub(super) struct Preferences {
    pub brief: bool,
    pub allow_extension: bool,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Change {
    pub revision: i64,
    pub uid: String,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    pub turn_id: String,
    pub branch: String,
    pub branch_position: i64,
    pub version: String,
    pub question: String,
    pub answer: String,
    pub displayed_bytes: usize,
    pub prior_hint: bool,
    pub quoted: bool,
    pub created_at: i64,
    pub revision: i64,
    pub lineage: Vec<Change>,
    pub evidence: Vec<Evidence>,
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Object {
    key: String,
    kind: Kind,
    label: String,
    condition: String,
    provenance: String,
    members: Vec<Member>,
}
#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Member {
    key: String,
    role: String,
}

fn valid_uid(uid: &str) -> bool {
    uid.len() == 32
        && uid
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
pub(super) fn nickname(name: &str) -> bool {
    (1..=12).contains(&name.chars().count())
        && name.chars().all(char::is_alphabetic)
        && wxt_engine::teaching::local_reply(name).is_none()
}

impl Record {
    fn valid(&self) -> bool {
        // A source starts at revision one. Quoting can occur only once.
        // Every other edit removes the old response permanently.
        let initial_or_quoted = 1 + i64::from(self.quoted);
        let valid_answer = if self.answer.is_empty() {
            self.version.is_empty() && self.revision > initial_or_quoted
        } else {
            self.revision == initial_or_quoted
                && valid_id(&self.version)
                && valid_text(&self.answer)
        };
        valid_answer
            && self.displayed_bytes == self.answer.len()
            && valid_text(&self.question)
            && valid_id(&self.turn_id)
            && valid_id(&self.branch)
            && (1..i64::MAX).contains(&self.branch_position)
            && (1..i64::MAX).contains(&self.revision)
            && (0..=253_402_300_799).contains(&self.created_at)
            && self
                .lineage
                .last()
                .is_some_and(|change| change.revision == self.revision)
            && self
                .lineage
                .iter()
                .all(|c| valid_uid(&c.uid) && c.revision > 0)
            && self
                .lineage
                .windows(2)
                .all(|w| w[0].revision.checked_add(1) == Some(w[1].revision))
    }

    fn recompute(&self, run: Extractor) -> Vec<Evidence> {
        let mut items = run(&self.question, &self.answer, self.prior_hint);
        if self.quoted {
            for item in &mut items {
                mark_quoted(item);
            }
        }
        items.sort_by(|a, b| (&a.key, a.source).cmp(&(&b.key, b.source)));
        items
    }

    /// The edit log may be extended, never forked. Reply text cannot be
    /// replaced by a user correction (only removed), and attribution can
    /// become a quotation but never silently revert to independent speech.
    pub(super) fn descends_from(&self, old: &Self) -> bool {
        self.branch == old.branch
            && self.branch_position == old.branch_position
            && self.created_at == old.created_at
            && self.prior_hint == old.prior_hint
            && self.lineage.starts_with(&old.lineage)
            && (!old.quoted || self.quoted)
            && (self.answer.is_empty()
                || (self.answer == old.answer
                    && self.version == old.version
                    && self.question == old.question))
            && (self.revision != old.revision
                || (self.quoted == old.quoted
                    && self.question == old.question
                    && self.answer == old.answer
                    && self.version == old.version))
    }
}

fn definitions(catalog: u32, records: &[Record]) -> Result<Vec<Object>> {
    let mut keys = BTreeSet::new();
    for e in records.iter().flat_map(|r| &r.evidence) {
        let def = definition_at(catalog, &e.key).ok_or(ArchiveError::Invalid)?;
        keys.insert(def.key);
        // Include the definition of a participant, without implying that
        // the student has shown any understanding of that participant.
        keys.extend(def.members.iter().map(|member| member.key));
    }
    keys.into_iter()
        .map(|key| {
            let d = definition_at(catalog, key).ok_or(ArchiveError::Invalid)?;
            Ok(Object {
                key: key.into(),
                kind: d.kind,
                label: d.label.into(),
                condition: d.condition.into(),
                provenance: d.provenance.into(),
                members: d
                    .members
                    .iter()
                    .map(|m| Member {
                        key: m.key.into(),
                        role: m.role.into(),
                    })
                    .collect(),
            })
        })
        .collect()
}

/// Return the original verifier after validating the packet structure.
/// Very early pre-release extractors allowed omitted hits, so their wire
/// observations are checked for structure only and discarded on decode.
fn validate(packet: &Packet) -> Result<Option<Extractor>> {
    if packet.version != VERSION
        || packet.format != FORMAT
        || !(1..=PROJECTOR_VERSION).contains(&packet.projector_version)
    {
        return Err(ArchiveError::Unsupported);
    }
    // A catalog and its extractor form a pair.
    let verifier: Option<Extractor> = match (packet.catalog_version, packet.extractor_version) {
        (1, 1 | 2) => None,
        (1, 3) => Some(extract_v1),
        (2, 4) => Some(extract_v2),
        (3, 5) => Some(extract_v3),
        (CATALOG_VERSION, EXTRACTOR_VERSION) => Some(extract),
        _ => return Err(ArchiveError::Unsupported),
    };
    let profile = &packet.student;
    if !(0..=253_402_300_799).contains(&packet.exported_at)
        || !valid_uid(&profile.uid)
        || !nickname(&profile.nickname)
        || !(1..=12).contains(&profile.grade)
        || !matches!(profile.language.as_str(), "zh" | "zh-CN" | "zh-TW" | "en")
        || !valid_id(&packet.generator)
    {
        return Err(ArchiveError::Invalid);
    }
    let d = &packet.discovery;
    if packet.records.len() > MAX_ITEMS
        || packet.deletions.len() > MAX_ITEMS
        || d.seen.len() + d.skipped.len() > MAX_ITEMS
    {
        return Err(ArchiveError::TooLarge);
    }
    let mut topics = BTreeSet::new();
    if d.seen
        .iter()
        .chain(&d.skipped)
        .any(|k| !valid_key(k) || !topics.insert(k))
    {
        return Err(ArchiveError::Invalid);
    }
    let mut turns = BTreeSet::new();
    let mut positions = BTreeSet::new();
    let mut revisions = BTreeSet::new();
    let mut versions = BTreeSet::new();
    let mut branches = BTreeSet::new();
    for r in &packet.records {
        if !r.valid()
            || !turns.insert(&r.turn_id)
            || !positions.insert((&r.branch, r.branch_position))
            || r.lineage.iter().any(|c| !revisions.insert(&c.uid))
            || !r.version.is_empty() && !versions.insert(&r.version)
        {
            return Err(ArchiveError::Invalid);
        }
        branches.insert(&r.branch);
        let mut seen = BTreeSet::new();
        for e in &r.evidence {
            if !seen.insert((&e.key, e.source))
                || e.extractor_version != packet.extractor_version
                || e.catalog_version != packet.catalog_version
            {
                return Err(ArchiveError::Invalid);
            }
            // The original catalog must own this key. Shared keys retain
            // identical meaning. Check role and assessment invariants on
            // a temporary copy only, leaving the wire observations intact.
            if definition_at(packet.catalog_version, &e.key).is_none() {
                return Err(ArchiveError::Invalid);
            }
            let mut check = e.clone();
            check.catalog_version = CATALOG_VERSION;
            check.extractor_version = EXTRACTOR_VERSION;
            if !check.is_valid() {
                return Err(ArchiveError::Invalid);
            }
        }
    }
    if packet
        .deletions
        .iter()
        .any(|id| !valid_id(id) || !turns.insert(id))
        || branches != packet.branches.iter().collect()
        || branches.len() != packet.branches.len()
        || definitions(packet.catalog_version, &packet.records)? != packet.knowledge
    {
        return Err(ArchiveError::Invalid);
    }
    Ok(verifier)
}

pub(super) fn encode(snapshot: Snapshot, replay: bool, exported_at: i64) -> Result<Vec<u8>> {
    rebuild(snapshot, replay, exported_at).map(|(bytes, _)| bytes)
}

/// During import these are also the exact, locally derived records to
/// persist. The size check and the transaction must agree on their contents.
pub(super) fn rebuild(
    snapshot: Snapshot,
    replay: bool,
    exported_at: i64,
) -> Result<(Vec<u8>, Vec<Record>)> {
    let mut records = snapshot.records;
    let mut branches = BTreeSet::new();
    let mut volume = 0usize;
    for record in &mut records {
        branches.insert(record.branch.clone());
        record.evidence = record.recompute(extract);
        volume += serde_json::to_vec(record)
            .map_err(|_| ArchiveError::Invalid)?
            .len();
        if volume > MAX_ARCHIVE_BYTES {
            return Err(ArchiveError::TooLarge);
        }
    }
    let packet = Packet {
        format: FORMAT.into(),
        version: VERSION,
        generator: env!("CARGO_PKG_VERSION").into(),
        extractor_version: EXTRACTOR_VERSION,
        catalog_version: CATALOG_VERSION,
        projector_version: PROJECTOR_VERSION,
        replay,
        exported_at,
        student: snapshot.student,
        preferences: snapshot.preferences,
        discovery: snapshot.discovery,
        branches: branches.into_iter().collect(),
        knowledge: definitions(CATALOG_VERSION, &records)?,
        records,
        deletions: snapshot.deletions,
    };
    let _ = validate(&packet)?;
    let bytes = serde_json::to_vec(&packet).map_err(|_| ArchiveError::Invalid)?;
    if bytes.len() > MAX_ARCHIVE_BYTES {
        return Err(ArchiveError::TooLarge);
    }
    Ok((bytes, packet.records))
}

pub(super) fn decode(bytes: &[u8]) -> Result<Packet> {
    let mut packet: Packet = serde_json::from_slice(bytes).map_err(|_| ArchiveError::Invalid)?;
    packet.knowledge.sort_by(|a, b| a.key.cmp(&b.key));
    let verifier = validate(&packet)?;
    for record in &mut packet.records {
        // Imported observations never become input to the projection.
        let mut observed = std::mem::take(&mut record.evidence);
        if let Some(run) = verifier {
            observed.sort_by(|a, b| (&a.key, a.source).cmp(&(&b.key, b.source)));
            if record.recompute(run) != observed {
                return Err(ArchiveError::Invalid);
            }
        }
    }
    Ok(packet)
}
