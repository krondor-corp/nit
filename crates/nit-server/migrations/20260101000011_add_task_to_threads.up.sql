-- Whether a thread is its worker's task: opened at spawn with the prompt
-- (or the issue's brief), and where nudges (worker_send) go. The agent
-- answers it like any other thread.
ALTER TABLE threads ADD COLUMN task INTEGER NOT NULL DEFAULT 0;
