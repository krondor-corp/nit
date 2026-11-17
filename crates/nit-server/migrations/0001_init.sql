-- Accounts, workspaces, and the keys that act for them.
--
-- Ids are UUIDs stored as 16-byte BLOBs; timestamps are RFC 3339 TEXT.

CREATE TABLE users (
    id            BLOB PRIMARY KEY NOT NULL,
    email         TEXT NOT NULL UNIQUE,
    name          TEXT NOT NULL,
    -- Which login provider created the account ('google' | 'dev-trust').
    -- An account belongs to that provider; they are never linked.
    auth_provider TEXT NOT NULL,
    -- The provider's stable id for the account (Google's `sub`).
    auth_subject  TEXT,
    is_admin      INTEGER NOT NULL DEFAULT 0,
    created_at    TEXT NOT NULL
);

-- A workspace owns everything that isn't an account: later, its repos,
-- shared context and conversations. Each user gets a personal one.
CREATE TABLE workspaces (
    id         BLOB PRIMARY KEY NOT NULL,
    slug       TEXT NOT NULL UNIQUE,
    name       TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE memberships (
    workspace_id BLOB NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    user_id      BLOB NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- 'owner' | 'member'
    role         TEXT NOT NULL,
    created_at   TEXT NOT NULL,
    PRIMARY KEY (workspace_id, user_id)
);
CREATE INDEX memberships_user ON memberships (user_id);

-- Bearer tokens for the CLI and agents. A key acts as its user, in one
-- workspace. Only the SHA-256 of the token is stored.
CREATE TABLE api_keys (
    id           BLOB PRIMARY KEY NOT NULL,
    user_id      BLOB NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    workspace_id BLOB NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    name         TEXT NOT NULL,
    token_hash   BLOB NOT NULL UNIQUE,
    -- The first characters of the token, to tell keys apart in a list.
    prefix       TEXT NOT NULL,
    created_at   TEXT NOT NULL,
    last_used_at TEXT,
    revoked_at   TEXT
);
CREATE INDEX api_keys_user ON api_keys (user_id);
