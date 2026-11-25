-- Everything said in a thread, by you, the agent, or nit, in order.
CREATE TABLE messages (
    id         TEXT PRIMARY KEY NOT NULL,
    thread_id  TEXT NOT NULL REFERENCES threads (id) ON DELETE CASCADE,
    -- you | agent | nit
    author     TEXT NOT NULL,
    body       TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX messages_thread ON messages (thread_id, created_at);
