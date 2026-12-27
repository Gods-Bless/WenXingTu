-- One foreground recording capability per student. A live process must issue
-- a new grant; existing, explicitly retained sources survive private mode.
CREATE TABLE memory_permissions (
    student_id TEXT PRIMARY KEY REFERENCES student_profiles(student_id),
    generation INTEGER NOT NULL CHECK (generation > 0),
    active INTEGER NOT NULL CHECK (active IN (0,1))
) STRICT;

-- A row exists only for a fully confirmed display. An edited student
-- statement invalidates the old answer and receipt together.
CREATE TABLE learning_sources (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    student_id TEXT NOT NULL REFERENCES memory_permissions(student_id),
    generation INTEGER NOT NULL CHECK (generation > 0),
    turn_id TEXT NOT NULL,
    branch TEXT NOT NULL,
    branch_position INTEGER NOT NULL CHECK (branch_position > 0),
    version TEXT NOT NULL,
    question TEXT NOT NULL,
    answer TEXT NOT NULL,
    displayed_bytes INTEGER NOT NULL CHECK (displayed_bytes = length(CAST(answer AS BLOB))),
    prior_hint INTEGER NOT NULL CHECK (prior_hint IN (0,1)),
    quoted INTEGER NOT NULL DEFAULT 0 CHECK (quoted IN (0,1)),
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    revision INTEGER NOT NULL DEFAULT 1 CHECK (revision > 0),
    CHECK ((version <> '' AND displayed_bytes > 0)
        OR (version = '' AND displayed_bytes = 0 AND revision > 1)),
    UNIQUE (student_id,turn_id),
    UNIQUE (student_id,branch,branch_position)
) STRICT;
CREATE INDEX learning_history ON learning_sources(student_id,id);
CREATE INDEX branch_history ON learning_sources(student_id,branch,id);

-- The only retained information for a deleted turn is an opaque identity.
CREATE TABLE memory_tombstones (
    student_id TEXT NOT NULL REFERENCES student_profiles(student_id),
    turn_id TEXT NOT NULL,
    PRIMARY KEY (student_id,turn_id)
) STRICT;

-- Revocation removes a source and all jobs, events and views in one commit.
-- Jobs remain present until the event transaction commits. A crash or lost
-- notification cannot leave a permanently claimed job.
CREATE TABLE learning_jobs (
    record_id INTEGER PRIMARY KEY REFERENCES learning_sources(id) ON DELETE CASCADE,
    generation INTEGER NOT NULL,
    revision INTEGER NOT NULL
) STRICT;

-- The event log contains only controlled observations, never summaries or
-- transcript excerpts. A zero-length set of observations is a valid result.
CREATE TABLE learning_events (
    record_id INTEGER PRIMARY KEY REFERENCES learning_sources(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    extractor INTEGER NOT NULL,
    catalog INTEGER NOT NULL,
    observations TEXT NOT NULL,
    observed_count INTEGER NOT NULL CHECK (observed_count >= 0)
) STRICT;

-- A replaceable projection, with one contribution for each object and role
-- per source. Both nodes and relationships have independent evidence.
CREATE TABLE learning_evidence (
    record_id INTEGER NOT NULL REFERENCES learning_events(record_id) ON DELETE CASCADE,
    object_key TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('student','teacher')),
    kind TEXT NOT NULL CHECK (kind IN ('concept','relation')),
    projector INTEGER NOT NULL,
    payload TEXT NOT NULL,
    PRIMARY KEY (record_id,object_key,role)
) STRICT;
CREATE INDEX object_history ON learning_evidence(object_key,record_id);
