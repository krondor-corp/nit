-- Shared context: the documents (skills, docs, roadmaps) a workspace
-- gives its agents, and every version each has had.

CREATE TABLE documents (
    id           BLOB PRIMARY KEY NOT NULL,
    workspace_id BLOB NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    -- A relative path, unique in the workspace: `skills/rust/errors.md`.
    path         TEXT NOT NULL,
    content      TEXT NOT NULL,
    -- A JSON array of tag names, sorted.
    tags         TEXT NOT NULL DEFAULT '[]',
    -- The latest version's number. Counts up from 1 and never repeats,
    -- across deletion and re-creation.
    version      INTEGER NOT NULL,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    -- Set when the document is deleted. The row and its history stay, so
    -- "what was this agent given" can still be answered.
    deleted_at   TEXT,
    UNIQUE (workspace_id, path)
);

-- One row per change, never updated. `documents` holds the latest; this
-- holds all of them.
CREATE TABLE document_versions (
    document_id BLOB NOT NULL REFERENCES documents (id) ON DELETE CASCADE,
    version     INTEGER NOT NULL,
    content     TEXT NOT NULL,
    tags        TEXT NOT NULL,
    -- Who made the change, and through what: an API key's name, or
    -- 'session' for the web client.
    author_id   BLOB REFERENCES users (id) ON DELETE SET NULL,
    via         TEXT NOT NULL,
    -- This version is the document being deleted.
    deleted     INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL,
    PRIMARY KEY (document_id, version)
);
