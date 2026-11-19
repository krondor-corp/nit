-- Workspaces, and the keys that act in them.
--
-- There are no user accounts: whoever holds a key acts in its workspace.
-- Keys are made and revoked on the server (`nit-server key …`).
--
-- Ids are UUIDs stored as 16-byte BLOBs; timestamps are RFC 3339 TEXT.

-- A workspace owns everything else: later, its connections (Linear,
-- GitHub), its profiles and repos.
CREATE TABLE workspaces (
    id         BLOB PRIMARY KEY NOT NULL,
    slug       TEXT NOT NULL UNIQUE,
    name       TEXT NOT NULL,
    created_at TEXT NOT NULL
);

-- Bearer tokens for the CLI and agents. A key acts in one workspace.
-- Only the SHA-256 of the token is stored.
CREATE TABLE api_keys (
    id           BLOB PRIMARY KEY NOT NULL,
    workspace_id BLOB NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    -- What the key is for: a machine, an agent.
    name         TEXT NOT NULL,
    token_hash   BLOB NOT NULL UNIQUE,
    -- The first characters of the token, to tell keys apart in a list.
    prefix       TEXT NOT NULL,
    created_at   TEXT NOT NULL,
    last_used_at TEXT,
    revoked_at   TEXT
);
CREATE INDEX api_keys_workspace ON api_keys (workspace_id);
