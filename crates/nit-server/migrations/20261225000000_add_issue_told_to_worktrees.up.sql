-- What a worker's agent was last told of its Linear issue, so that what a
-- person changes or says there afterwards is told to it once: a hash of
-- its title and one of its description (each its own, so a change of one
-- is told apart from a change of the other), and when the newest comment
-- it has been given, or that is not for it (a bot's), was written, by
-- Linear's clock. First set by the spawn, from what the brief says. NULL
-- hashes: not known, so the next look takes the issue as it finds it.
ALTER TABLE worktrees ADD COLUMN issue_title TEXT;
ALTER TABLE worktrees ADD COLUMN issue_description TEXT;
ALTER TABLE worktrees ADD COLUMN issue_comments_to TEXT;
