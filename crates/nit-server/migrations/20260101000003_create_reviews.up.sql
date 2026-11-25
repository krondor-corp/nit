-- A set of threads for one worker, written together and delivered
-- together: while it is open, the threads started for its worker are
-- held in it.
CREATE TABLE reviews (
    id          TEXT PRIMARY KEY NOT NULL,
    worktree_id TEXT NOT NULL REFERENCES worktrees (id) ON DELETE CASCADE,
    -- open | sent
    state       TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    sent_at     TEXT
);

-- A worker has one review open at a time.
CREATE UNIQUE INDEX reviews_open ON reviews (worktree_id) WHERE state = 'open';
