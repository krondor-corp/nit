-- A repo is a checkout on this machine, registered under a name. It is
-- not identified by its remote: two clones of one remote are two repos.
-- Nothing here says whose it is; one nit serves one OS account.
--
-- Ids are UUIDs as TEXT; timestamps are RFC 3339 TEXT.
CREATE TABLE repos (
    id         TEXT PRIMARY KEY NOT NULL,
    name       TEXT NOT NULL UNIQUE,
    -- The main checkout's directory, absolute.
    path       TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL
);
