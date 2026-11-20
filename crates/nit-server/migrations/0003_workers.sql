-- Repos and the workers spawned in them.

-- A checkout on the server's machine, by name. Not identified by its
-- remote URL.
CREATE TABLE repos (
    id           BLOB PRIMARY KEY NOT NULL,
    workspace_id BLOB NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    name         TEXT NOT NULL,
    -- The main checkout's directory, absolute.
    path         TEXT NOT NULL,
    created_at   TEXT NOT NULL,
    UNIQUE (workspace_id, name)
);

-- One line of work: a worktree of a repo and an agent's session in it.
CREATE TABLE workers (
    id           BLOB PRIMARY KEY NOT NULL,
    workspace_id BLOB NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    repo_id      BLOB NOT NULL REFERENCES repos (id),
    branch       TEXT NOT NULL,
    -- What the branch was asked to fork from: any ref, another worker's
    -- branch included. NULL is the repo's default.
    base         TEXT,
    -- The worker this one reports to.
    parent_id    BLOB REFERENCES workers (id) ON DELETE SET NULL,
    prompt       TEXT,
    -- The session's command, when the spawn named one.
    command      TEXT,
    -- The worktree this worker made, or is making.
    path         TEXT,
    mux          TEXT NOT NULL,
    session      TEXT,
    -- starting | running | failed | exited
    state        TEXT NOT NULL,
    -- worktree | session: the step under way, or the one that failed.
    phase        TEXT,
    -- working | idle | waiting: what the agent's hooks last reported.
    activity     TEXT,
    error        TEXT,
    -- The key the worker's session calls back with.
    api_key_id   BLOB REFERENCES api_keys (id) ON DELETE SET NULL,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    -- A branch is worked by one worker: two spawns of it can't both win.
    UNIQUE (repo_id, branch)
);
CREATE INDEX workers_workspace ON workers (workspace_id);
