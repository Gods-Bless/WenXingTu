-- One request, one hold and at most one settlement per attempt. Limits are
-- immutable snapshots for checking exact replays. A released hold remains
-- addressable so a duplicate command cannot recreate the send permission.
CREATE TABLE model_attempts (
    attempt_id TEXT PRIMARY KEY,
    turn_id TEXT NOT NULL,
    student_id TEXT NOT NULL REFERENCES student_profiles(student_id),
    account TEXT NOT NULL,
    model TEXT NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    estimated_in INTEGER NOT NULL CHECK (estimated_in >= 0),
    estimated_out INTEGER NOT NULL CHECK (estimated_out >= 0),
    estimated_cost INTEGER NOT NULL CHECK (estimated_cost >= 0),
    account_cost INTEGER NOT NULL CHECK (account_cost >= 0),
    account_tokens INTEGER NOT NULL CHECK (account_tokens >= 0),
    account_requests INTEGER NOT NULL CHECK (account_requests >= 0),
    student_cost INTEGER NOT NULL CHECK (student_cost >= 0),
    student_tokens INTEGER NOT NULL CHECK (student_tokens >= 0),
    student_requests INTEGER NOT NULL CHECK (student_requests >= 0),
    state TEXT NOT NULL CHECK (state IN ('reserved','sending','pending','released','settled')),
    actual_in INTEGER CHECK (actual_in >= 0),
    actual_out INTEGER CHECK (actual_out >= 0),
    actual_cost INTEGER CHECK (actual_cost >= 0),
    CHECK ((state = 'settled' AND actual_in IS NOT NULL AND actual_out IS NOT NULL AND actual_cost IS NOT NULL)
        OR (state <> 'settled' AND actual_in IS NULL AND actual_out IS NULL AND actual_cost IS NULL))
) STRICT;

CREATE INDEX billable_scope ON model_attempts(account, student_id) WHERE state <> 'released';
CREATE INDEX outstanding ON model_attempts(state) WHERE state IN ('reserved','sending');
