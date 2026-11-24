-- A Linear API key, under a name of the account's choosing. A key
-- reaches one Linear workspace, so an account can have more than one.
CREATE TABLE linear_connections (
    name       TEXT PRIMARY KEY NOT NULL,
    api_key    TEXT NOT NULL,
    created_at TEXT NOT NULL
);
