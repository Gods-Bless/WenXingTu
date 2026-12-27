-- One local policy per account across all its student profiles and sessions.
-- The immutable reservation snapshots in model_attempts remain untouched.
CREATE TABLE account_limits (
    account TEXT PRIMARY KEY,
    budget_fen INTEGER NOT NULL CHECK (budget_fen BETWEEN 1 AND 10000),
    max_requests INTEGER NOT NULL CHECK (max_requests BETWEEN 1 AND 1000)
) STRICT;
