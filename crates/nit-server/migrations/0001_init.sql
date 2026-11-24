-- One nit serves one OS account: what is here belongs to the account
-- the daemon runs as. There are no users, workspaces or keys.
--
-- Ids are UUIDs stored as 16-byte BLOBs; timestamps are RFC 3339 TEXT.

-- A checkout on this machine, by name. Not identified by its remote URL.
CREATE TABLE repos (
    id         BLOB PRIMARY KEY NOT NULL,
    name       TEXT NOT NULL UNIQUE,
    -- The main checkout's directory, absolute.
    path       TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL
);

-- A Linear API key, by a name of the account's choosing. An account can
-- have more than one: a key reaches one Linear workspace.
CREATE TABLE linear_connections (
    name       TEXT PRIMARY KEY NOT NULL,
    api_key    TEXT NOT NULL,
    created_at TEXT NOT NULL
);

-- A worktree nit made, in a registered repo: what nit tracks. An agent's
-- session is something it may have.
CREATE TABLE worktrees (
    id         BLOB PRIMARY KEY NOT NULL,
    repo_id    BLOB NOT NULL REFERENCES repos (id),
    branch     TEXT NOT NULL,
    -- What the branch was asked to fork from: any ref, another
    -- worktree's branch included. NULL is the repo's default.
    base       TEXT,
    -- The worktree whose agent this one's reports to.
    parent_id  BLOB REFERENCES worktrees (id) ON DELETE SET NULL,
    -- Where it is. Set before it is made, so a half-made one is still
    -- nit's to remove; unset again if nothing of nit's is there.
    path       TEXT,
    -- The Linear issue it is for, as `KRO-12`.
    issue      TEXT,
    -- starting | ready | running | failed | exited
    state      TEXT NOT NULL,
    -- worktree | session: the step under way, or the one that failed.
    phase      TEXT,
    error      TEXT,

    -- The agent in it, if it has or had one.
    prompt     TEXT,
    -- Which of the machine's agents: the one the spawn named, else the
    -- repo's, else the default, recorded once it is known.
    agent      TEXT,
    -- Whether pickup started the agent, by a rule, or a person did. Only
    -- the first counts against `max_workers`.
    picked_up  INTEGER NOT NULL DEFAULT 0,
    mux        TEXT,
    session    TEXT,
    -- working | idle | waiting: what the agent's hooks last reported.
    activity   TEXT,

    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    -- A branch has one worktree here: two requests for it can't both win.
    UNIQUE (repo_id, branch)
);
-- An issue is worked in one place.
CREATE UNIQUE INDEX worktrees_issue ON worktrees (issue) WHERE issue IS NOT NULL;
