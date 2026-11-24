-- Whether pickup started the agent in a worktree, by a rule, or a person
-- did. Only the first counts against `max_workers`.
ALTER TABLE worktrees ADD COLUMN picked_up INTEGER NOT NULL DEFAULT 0;
