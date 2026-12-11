-- Whether the config declares the repo (`origin` and `path` under
-- `[repos.<name>]`), not `nit repo add`: such a repo is forgotten when
-- its entry is taken out of the config. INTEGER, 0 or 1.
ALTER TABLE repos ADD COLUMN declared INTEGER NOT NULL DEFAULT 0;
