-- Every change of a thread's state, in order: who made it, from what, to
-- what, when, and the message it came with. A thread's history; its
-- state is the last event's `to_state` (the `threads.state` column is
-- that, kept for queries, written in the same transaction).
--
-- Added on its own while a playground was mid-test; folded into the
-- initial migration at the next wipe.
CREATE TABLE thread_events (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    thread_id   TEXT NOT NULL REFERENCES threads (id) ON DELETE CASCADE,
    -- NULL when the thread was started.
    from_state  TEXT,
    to_state    TEXT NOT NULL,
    -- you | agent | nit | github, and who, when that isn't the kind.
    actor       TEXT NOT NULL,
    actor_name  TEXT,
    message_id  TEXT REFERENCES messages (id) ON DELETE SET NULL,
    at          TEXT NOT NULL
);

CREATE INDEX thread_events_thread ON thread_events (thread_id, id);
