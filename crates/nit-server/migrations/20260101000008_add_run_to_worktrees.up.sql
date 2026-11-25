-- What a worker's agent was started with, and the session it started:
-- what resuming it takes. `run` is JSON: the agent's name, its
-- harness's name and provider, and the line that started it (program,
-- config directory, model, arguments), as they were then. The config
-- can change after; the worker is resumed as it was started.
ALTER TABLE worktrees ADD COLUMN run TEXT;
ALTER TABLE worktrees ADD COLUMN harness_session TEXT;
