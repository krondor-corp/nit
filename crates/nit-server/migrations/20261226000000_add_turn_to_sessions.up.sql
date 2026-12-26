-- A worker's agent runs subagents, some of them after its own turn has
-- ended, and their hooks report in its session. So what the worker is
-- doing (`activity`) is worked out from two things: where its own agent's
-- turn is (working | idle), and which agents have a question open that
-- only a person can answer.
ALTER TABLE sessions ADD COLUMN turn TEXT;
-- JSON: the subagents' ids, null for the worker's own agent.
ALTER TABLE sessions ADD COLUMN asking TEXT NOT NULL DEFAULT '[]';
-- An agent asks in its turn.
UPDATE sessions SET turn = CASE activity WHEN 'waiting' THEN 'working' ELSE activity END;
