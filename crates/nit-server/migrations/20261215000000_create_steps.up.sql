-- What a worker's agent did, one row a step (a prompt, a tool call, a
-- stop), as its hooks reported it. Kept for good, as threads are: found
-- by repo and branch, it outlives the worktree, and nothing caps how
-- many. It is the record of how the work was done, so inputs and outputs
-- are kept whole (up to a cap per field, with the whole size of a cut
-- one), with the secrets the daemon knows taken out.
CREATE TABLE steps (
    seq         INTEGER PRIMARY KEY AUTOINCREMENT,
    worktree_id TEXT REFERENCES worktrees (id) ON DELETE SET NULL,
    repo        TEXT NOT NULL,
    branch      TEXT NOT NULL,
    -- The harness's session it happened in.
    session     TEXT,
    at          TEXT NOT NULL,
    -- When a tool call ended.
    ended_at    TEXT,
    -- prompt | tool | stopped | waiting | compacted
    kind        TEXT NOT NULL,
    tool        TEXT,
    -- One line for showing: a command's first line, a path, a pattern.
    subject     TEXT,
    -- running | ok | failed: a tool call's.
    status      TEXT,
    -- A prompt, whole.
    text        TEXT,
    -- JSON, as the harness gave it; when cut, the start of that JSON,
    -- and `*_size` its whole size in bytes.
    input       TEXT,
    input_size  INTEGER,
    output      TEXT,
    output_size INTEGER,
    -- The harness's id for a tool call: its end finds its start by it.
    tool_use_id TEXT
);

CREATE INDEX steps_by_branch ON steps (repo, branch, seq);
CREATE INDEX steps_by_worktree ON steps (worktree_id, seq);
CREATE INDEX steps_by_call ON steps (worktree_id, tool_use_id);
