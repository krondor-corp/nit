-- Whether a worker's session has been used: its agent's hooks have
-- reported from it. A session is the harness's once it has been told
-- something; one never used is started again under its id, not resumed.
-- nit's own record decides this, not the harness's files.
ALTER TABLE worktrees ADD COLUMN session_used INTEGER NOT NULL DEFAULT 0;
