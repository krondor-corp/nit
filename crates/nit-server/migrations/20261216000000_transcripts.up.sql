-- What a worker's agent says is in its harness's transcript, not in any
-- hook: where that file is, and how far into it the daemon has read.
ALTER TABLE sessions ADD COLUMN transcript TEXT;
ALTER TABLE sessions ADD COLUMN transcript_read INTEGER NOT NULL DEFAULT 0;

-- The transcript line a step was read from, when it was: a line read
-- again is not kept twice.
ALTER TABLE steps ADD COLUMN line TEXT;
CREATE INDEX steps_by_line ON steps (worktree_id, line);

-- The tokens each of the model's messages took, as a worker's transcript
-- says: for what a turn cost. Kept for good, by repo and branch, as
-- steps are.
CREATE TABLE token_usage (
    -- The model's id for the message.
    message                     TEXT PRIMARY KEY NOT NULL,
    worktree_id                 TEXT REFERENCES worktrees (id) ON DELETE SET NULL,
    repo                        TEXT NOT NULL,
    branch                      TEXT NOT NULL,
    -- The harness's session it was in.
    session                     TEXT,
    at                          TEXT NOT NULL,
    model                       TEXT,
    input_tokens                INTEGER NOT NULL,
    output_tokens               INTEGER NOT NULL,
    cache_creation_input_tokens INTEGER NOT NULL,
    cache_read_input_tokens     INTEGER NOT NULL
);

CREATE INDEX token_usage_by_branch ON token_usage (repo, branch, at);
