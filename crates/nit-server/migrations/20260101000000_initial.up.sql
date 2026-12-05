-- nit's schema. One OS account's nit: nothing here says whose anything is.
-- Ids are UUIDs as TEXT; timestamps are RFC 3339 TEXT; booleans INTEGER.
--
-- What is not here: the config (config.toml, prompt.md), the Linear key
-- (the daemon's environment), snapshots (git refs under refs/nit/ in each
-- repo), and anything derived (a session's liveness from the
-- multiplexer, pickup's decisions from Linear and the config).

-- A checkout on this machine, registered under a name. Not identified by
-- its remote: two clones of one remote are two repos.
CREATE TABLE repos (
    id         TEXT PRIMARY KEY NOT NULL,
    name       TEXT NOT NULL UNIQUE,
    -- The main checkout's directory, absolute.
    path       TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL
);

-- A worktree nit made in a registered repo: a line of work on a branch.
-- State is this row, changed as things happen, never inferred by
-- scanning a repo.
CREATE TABLE worktrees (
    id         TEXT PRIMARY KEY NOT NULL,
    repo_id    TEXT NOT NULL REFERENCES repos (id),
    branch     TEXT NOT NULL,
    -- What the branch was asked to fork from: any ref, another
    -- worktree's branch included. NULL is the repo's default.
    base       TEXT,
    -- Where it is. Set before it is made, so a half-made one is still
    -- nit's to remove; unset again if nothing of nit's is there.
    path       TEXT,
    -- The Linear issue it is for, as `KRO-12`.
    issue      TEXT,
    -- Its branch's PR on GitHub, once nit has found it: its number and
    -- page, and as last read whether it is a draft and open | merged |
    -- closed.
    pr_number  INTEGER,
    pr_url     TEXT,
    pr_draft   INTEGER,
    pr_state   TEXT,
    -- starting | ready | running | failed | exited: of the worktree and
    -- its worker's session together.
    state      TEXT NOT NULL,
    -- worktree | session: the step under way, or the one that failed.
    phase      TEXT,
    error      TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    -- A branch has one worktree here: two requests for it can't both win.
    UNIQUE (repo_id, branch)
);

-- An issue is worked in one place.
CREATE UNIQUE INDEX worktrees_issue ON worktrees (issue) WHERE issue IS NOT NULL;

-- The worker in a worktree: an agent's session, continued for as long as
-- the worktree lasts. One per worktree for now, keyed by it; a second
-- (a reviewer, say) is a key of its own. (Not `workers`: the job
-- queue's table has that name, and SQLite's names ignore case.)
CREATE TABLE sessions (
    worktree_id     TEXT PRIMARY KEY NOT NULL REFERENCES worktrees (id) ON DELETE CASCADE,
    -- The worktree whose worker this one reports to.
    parent_id       TEXT REFERENCES worktrees (id) ON DELETE SET NULL,
    -- The agent asked for: the spawn's, else the repo's, else the
    -- default. Set again from `run` once it starts.
    agent           TEXT,
    -- JSON: what started it (agent, harness, provider, program, config
    -- dir, line), as it was then, with `version`. It is resumed so.
    run             TEXT,
    -- The harness's session id nit minted for it.
    harness_session TEXT,
    -- Whether the session has been told anything (its hooks reported):
    -- one never used is started again under its id, not resumed.
    session_used    INTEGER NOT NULL DEFAULT 0,
    -- Pickup started it, rather than a person: counts against max_workers.
    picked_up       INTEGER NOT NULL DEFAULT 0,
    -- The multiplexer it runs in, and its session's name there.
    mux             TEXT,
    mux_session     TEXT,
    -- working | idle | waiting: what its hooks last reported.
    activity        TEXT,
    -- Stops held in a row with threads unanswered: handed back to you
    -- after a few.
    stops_held      INTEGER NOT NULL DEFAULT 0,
    -- ready | draft: how it opens its PR. In `draft`, what the PR hears
    -- reaches the agent only while it is a draft.
    pr_mode         TEXT NOT NULL DEFAULT 'ready'
);

-- What nit has said about a worker's PR in its task thread (a failing
-- check, a conflict), each once per head commit: `check:<name>@<sha>`,
-- `conflict@<sha>`.
CREATE TABLE pr_reports (
    worktree_id TEXT NOT NULL REFERENCES worktrees (id) ON DELETE CASCADE,
    what        TEXT NOT NULL,
    PRIMARY KEY (worktree_id, what)
);

-- Threads for one worker, written together and delivered together:
-- while it is open, threads started for its worker are held in it.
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

-- A conversation with a worker's agent about one concern: its task, the
-- worker, a file, or lines of one. Kept for good: removing the worktree
-- only unlinks it, which is why its repo and branch are kept here too.
CREATE TABLE threads (
    id            TEXT PRIMARY KEY NOT NULL,
    worktree_id   TEXT REFERENCES worktrees (id) ON DELETE SET NULL,
    repo          TEXT NOT NULL,
    branch        TEXT NOT NULL,
    review_id     TEXT REFERENCES reviews (id) ON DELETE SET NULL,
    -- The worker's task: opened at spawn with its prompt; nudges go in it.
    task          INTEGER NOT NULL DEFAULT 0,
    -- nit | github: where it was started. A GitHub review thread's id is
    -- `external_id`, what answers are mirrored to.
    source        TEXT NOT NULL DEFAULT 'nit',
    external_id   TEXT,
    -- What it is on: nothing (the worker), a file, or lines of a file in
    -- a snapshot, quoted as they were.
    path          TEXT,
    line_start    INTEGER,
    line_end      INTEGER,
    snapshot      TEXT,
    quote         TEXT,
    -- pending | delivered | answered | resolved | ignored: the last
    -- event's (`thread_events`), kept here for queries.
    state         TEXT NOT NULL,
    -- The commit the agent said dealt with it.
    addressed_by  TEXT,
    -- Something happened in it you have not seen.
    unread        INTEGER NOT NULL DEFAULT 0,
    -- When the agent read it since it was last given it.
    agent_read_at TEXT,
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL
);

CREATE INDEX threads_worktree ON threads (worktree_id, state);

-- A GitHub thread is one nit thread.
CREATE UNIQUE INDEX threads_external ON threads (source, external_id)
    WHERE external_id IS NOT NULL;

-- A thread's messages, in order: by you, the agent, or nit.
CREATE TABLE messages (
    id         TEXT PRIMARY KEY NOT NULL,
    thread_id  TEXT NOT NULL REFERENCES threads (id) ON DELETE CASCADE,
    -- you | agent | nit | github
    author     TEXT NOT NULL,
    -- Who, when that isn't the kind: a GitHub login.
    author_name TEXT,
    -- Its id where it was written or mirrored to (a GitHub comment's):
    -- so it is read in once, and the agent's mirrored answers are not
    -- read back as someone else's.
    external_id TEXT,
    body       TEXT NOT NULL,
    -- The worktree as it was said: what changed between two messages is
    -- the diff between theirs.
    snapshot   TEXT,
    -- The lines it quotes, from a snapshot shown to whoever wrote it.
    path       TEXT,
    line_start INTEGER,
    line_end   INTEGER,
    quote      TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX messages_thread ON messages (thread_id, created_at);

-- Every change of a thread's state, in order: who made it, from what, to
-- what, when, and the message it came with. A thread's history; its
-- state is the last event's `to_state` (the `threads.state` column is
-- that, kept for queries, written in the same transaction).
CREATE TABLE thread_events (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    thread_id   TEXT NOT NULL REFERENCES threads (id) ON DELETE CASCADE,
    -- NULL when the thread was started.
    from_state  TEXT,
    to_state    TEXT NOT NULL,
    -- you | agent | nit | github, and who, when that isn't the kind.
    actor       TEXT NOT NULL,
    actor_name  TEXT,
    message_id  TEXT REFERENCES messages (id) ON DELETE SET NULL,
    at          TEXT NOT NULL
);

CREATE INDEX thread_events_thread ON thread_events (thread_id, id);

-- What nit is to post to GitHub for the agent, one row per action,
-- written in the same transaction as what the agent said. A sender
-- claims a row (pending -> sending, one winner), posts it, and marks it
-- sent; so each is posted once, in order (`id`) within its thread. A
-- post that fails goes back to pending, and after a few tries is
-- failed, with why.
CREATE TABLE outbox (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    thread_id  TEXT NOT NULL REFERENCES threads (id) ON DELETE CASCADE,
    -- The message a reply posts.
    message_id TEXT REFERENCES messages (id) ON DELETE CASCADE,
    -- reply | resolve
    kind       TEXT NOT NULL,
    -- pending | sending | sent | failed
    state      TEXT NOT NULL DEFAULT 'pending',
    attempts   INTEGER NOT NULL DEFAULT 0,
    error      TEXT,
    created_at TEXT NOT NULL,
    sent_at    TEXT
);

CREATE INDEX outbox_pending ON outbox (state, id);
