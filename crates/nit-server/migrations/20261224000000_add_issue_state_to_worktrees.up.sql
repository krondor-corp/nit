-- A worker is ended when its Linear issue is closed, and only by the
-- change: one started on an issue that was closed already is left. So the
-- issue's state (Linear's type: started, completed, …) is kept here, first
-- as the spawn read it, then as each look finds it. A look that has yet
-- to act on a closed issue (its agent is mid-turn) leaves it as it was,
-- and so sees the change again. NULL until it is first read.
ALTER TABLE worktrees ADD COLUMN issue_state TEXT;
