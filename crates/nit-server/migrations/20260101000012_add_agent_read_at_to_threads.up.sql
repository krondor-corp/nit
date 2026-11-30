-- When the agent last read a thread (thread_get, from its own worker's
-- session) since it was last given it: read and not answered, with the
-- worker working, is what it is on.
ALTER TABLE threads ADD COLUMN agent_read_at TEXT;
