-- What nit is to post to GitHub for the agent, one row per action,
-- written in the same transaction as what the agent said. A sender
-- claims a row (pending -> sending, one winner), posts it, and marks it
-- sent; so each is posted once, in order (`id`) within its thread. A
-- post that fails goes back to pending, and after a few tries is
-- failed, with why.
--
-- Added on its own while a playground was mid-test; folded into the
-- initial migration at the next wipe.
CREATE TABLE outbox (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    thread_id  TEXT NOT NULL REFERENCES threads (id) ON DELETE CASCADE,
    -- The message a reply posts.
    message_id TEXT REFERENCES messages (id) ON DELETE CASCADE,
    -- reply | resolve
    kind       TEXT NOT NULL,
    -- pending | sending | sent | failed
    state      TEXT NOT NULL DEFAULT 'pending',
    attempts   INTEGER NOT NULL DEFAULT 0,
    error      TEXT,
    created_at TEXT NOT NULL,
    sent_at    TEXT
);

CREATE INDEX outbox_pending ON outbox (state, id);
