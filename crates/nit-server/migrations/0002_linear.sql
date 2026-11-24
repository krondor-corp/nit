-- Linear: the connections nit reads issues through, and which issue a
-- worktree is for.

-- A Linear API key, by a name of the account's choosing. An account can
-- have more than one: a key reaches one Linear workspace.
CREATE TABLE linear_connections (
    name       TEXT PRIMARY KEY NOT NULL,
    api_key    TEXT NOT NULL,
    created_at TEXT NOT NULL
);

-- The Linear issue a worktree was made for, as `KRO-12`.
ALTER TABLE worktrees ADD COLUMN issue TEXT;
-- An issue is worked in one place.
CREATE UNIQUE INDEX worktrees_issue ON worktrees (issue) WHERE issue IS NOT NULL;
