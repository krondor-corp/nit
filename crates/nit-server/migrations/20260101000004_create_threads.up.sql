-- Feedback for a worker: on the worker, on a file, or on lines of one.
-- Kept for good, as the record of what was asked and what came of it:
-- removing the worktree only unlinks it, which is why its repo and
-- branch are kept here too.
CREATE TABLE threads (
    id           TEXT PRIMARY KEY NOT NULL,
    worktree_id  TEXT REFERENCES worktrees (id) ON DELETE SET NULL,
    repo         TEXT NOT NULL,
    branch       TEXT NOT NULL,
    review_id    TEXT REFERENCES reviews (id) ON DELETE SET NULL,
    -- What it is on: nothing (the worker), a file, or lines of a file
    -- in a snapshot, quoted as they were.
    path         TEXT,
    line_start   INTEGER,
    line_end     INTEGER,
    snapshot     TEXT,
    quote        TEXT,
    -- pending | delivered | answered | resolved | ignored | escalated
    state        TEXT NOT NULL,
    -- The commit the agent said dealt with it.
    addressed_by TEXT,
    -- Something happened in it you have not seen: what the inbox lists.
    unread       INTEGER NOT NULL DEFAULT 0,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);

CREATE INDEX threads_worktree ON threads (worktree_id, state);
