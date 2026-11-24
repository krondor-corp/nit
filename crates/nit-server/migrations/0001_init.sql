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

-- One line of work: a worktree of a repo and an agent's session in it.
CREATE TABLE workers (
    id           BLOB PRIMARY KEY NOT NULL,
    repo_id      BLOB NOT NULL REFERENCES repos (id),
    branch       TEXT NOT NULL,
    -- What the branch was asked to fork from: any ref, another worker's
    -- branch included. NULL is the repo's default.
    base         TEXT,
    -- The worker this one reports to.
    parent_id    BLOB REFERENCES workers (id) ON DELETE SET NULL,
    prompt       TEXT,
    -- Which of the machine's agents it runs: the one its spawn named,
    -- else the repo's, else the default, recorded once it is known.
    agent        TEXT,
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
