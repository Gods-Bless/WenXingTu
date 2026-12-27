CREATE TABLE schema_migrations (
    version      INTEGER PRIMARY KEY,
    name         TEXT NOT NULL,
    source       TEXT NOT NULL,
    app_version  TEXT NOT NULL,
    installed_at INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;

CREATE TABLE student_profiles (
    student_id TEXT PRIMARY KEY,
    nickname   TEXT NOT NULL,
    grade      INTEGER NOT NULL CHECK (grade BETWEEN 1 AND 12),
    language   TEXT NOT NULL,
    version    INTEGER NOT NULL CHECK (version > 0)
) STRICT;

-- Only explicit preferences. No transcript, model prompt or history column.
CREATE TABLE preferences (
    student_id       TEXT PRIMARY KEY REFERENCES student_profiles(student_id),
    concise          INTEGER NOT NULL CHECK (concise IN (0, 1)),
    allow_extensions INTEGER NOT NULL CHECK (allow_extensions IN (0, 1))
) STRICT;

-- Secret material stays in the host keychain. This is only a numeric slot.
CREATE TABLE account_slots (
    account TEXT PRIMARY KEY,
    slot INTEGER NOT NULL CHECK (slot >= 0)
) STRICT;
