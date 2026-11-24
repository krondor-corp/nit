-- One nit serves one OS account. There are no users and no workspaces:
-- what is here belongs to the account the server runs as.
--
-- Ids are UUIDs stored as 16-byte BLOBs; timestamps are RFC 3339 TEXT.

-- Bearer tokens for callers that are not the account's own CLI: a
-- worker's session calling back, another machine. Only the SHA-256 of
-- the token is stored.
CREATE TABLE api_keys (
    id           BLOB PRIMARY KEY NOT NULL,
    -- What the key is for: a machine, a worker.
    name         TEXT NOT NULL,
    token_hash   BLOB NOT NULL UNIQUE,
    -- The first characters of the token, to tell keys apart in a list.
    prefix       TEXT NOT NULL,
    created_at   TEXT NOT NULL,
    last_used_at TEXT,
    revoked_at   TEXT
);

-- A checkout on this machine, by name. Not identified by its remote URL.
CREATE TABLE repos (
    id         BLOB PRIMARY KEY NOT NULL,
    name       TEXT NOT NULL UNIQUE,
    -- The main checkout's directory, absolute.
    path       TEXT NOT NULL,
    created_at TEXT NOT NULL
);

-- A worktree nit made, in a registered repo: what nit tracks. An agent's
-- session is something it may have.
CREATE TABLE worktrees (
    id           BLOB PRIMARY KEY NOT NULL,
    repo_id      BLOB NOT NULL REFERENCES repos (id),
    branch       TEXT NOT NULL,
    -- What the branch was asked to fork from: any ref, another
    -- worktree's branch included. NULL is the repo's default.
    base         TEXT,
    -- The worktree whose agent this one's reports to.
    parent_id    BLOB REFERENCES worktrees (id) ON DELETE SET NULL,
    -- Where it is. Set before it is made, so a half-made one is still
    -- nit's to remove; unset again if nothing of nit's is there.
    path         TEXT,
    -- starting | ready | running | failed | exited
    state        TEXT NOT NULL,
    -- worktree | session: the step under way, or the one that failed.
    phase        TEXT,
    error        TEXT,

    -- The agent in it, if it has or had one.
    prompt       TEXT,
    -- Which of the machine's agents: the one the spawn named, else the
    -- repo's, else the default, recorded once it is known.
    agent        TEXT,
    mux          TEXT,
    session      TEXT,
    -- working | idle | waiting: what the agent's hooks last reported.
    activity     TEXT,
    -- The key the agent's session calls back with.
    api_key_id   BLOB REFERENCES api_keys (id) ON DELETE SET NULL,

    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    -- A branch has one worktree here: two requests for it can't both win.
    UNIQUE (repo_id, branch)
);
