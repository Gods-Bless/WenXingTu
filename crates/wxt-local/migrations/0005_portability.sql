-- A local profile number, nickname or credential is never the transfer ID.
CREATE TABLE portable_profiles (
    student_id TEXT PRIMARY KEY REFERENCES student_profiles(student_id),
    uid TEXT NOT NULL UNIQUE CHECK (length(uid)=32 AND uid NOT GLOB '*[^0-9a-f]*'),
    discovery_off INTEGER NOT NULL DEFAULT 0 CHECK (discovery_off IN (0,1))
) STRICT;
INSERT INTO portable_profiles(student_id,uid)
    SELECT student_id,lower(hex(randomblob(16))) FROM student_profiles;
CREATE TRIGGER portable_profile_created AFTER INSERT ON student_profiles
BEGIN
    INSERT INTO portable_profiles(student_id,uid)
        VALUES(NEW.student_id,lower(hex(randomblob(16))));
END;

CREATE TABLE discovery_choices (
    student_id TEXT NOT NULL REFERENCES portable_profiles(student_id),
    topic TEXT NOT NULL,
    skipped INTEGER NOT NULL CHECK (skipped IN (0,1)),
    PRIMARY KEY (student_id,topic)
) STRICT;

-- Opaque change markers preserve ancestry but not superseded student text.
-- Pre-upgrade rows start with the current revision, never synthetic ancestors.
CREATE TABLE turn_lineage (
    record_id INTEGER NOT NULL REFERENCES learning_sources(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL CHECK (revision>0),
    uid TEXT NOT NULL UNIQUE CHECK (length(uid)=32 AND uid NOT GLOB '*[^0-9a-f]*'),
    PRIMARY KEY (record_id,revision)
) STRICT;
INSERT INTO turn_lineage(record_id,revision,uid)
    SELECT id,revision,lower(hex(randomblob(16))) FROM learning_sources;
CREATE TRIGGER lineage_created AFTER INSERT ON learning_sources
BEGIN
    INSERT INTO turn_lineage(record_id,revision,uid)
        VALUES(NEW.id,NEW.revision,lower(hex(randomblob(16))));
END;
CREATE TRIGGER lineage_changed AFTER UPDATE OF revision ON learning_sources
    WHEN OLD.revision<>NEW.revision
BEGIN
    INSERT INTO turn_lineage(record_id,revision,uid)
        VALUES(NEW.id,NEW.revision,lower(hex(randomblob(16))));
END;
