-- How many times in a row the agent was kept from stopping with threads
-- it had not answered. After a few, nit escalates them for it, so an
-- agent that cannot answer is never held forever.
ALTER TABLE worktrees ADD COLUMN stops_held INTEGER NOT NULL DEFAULT 0;
