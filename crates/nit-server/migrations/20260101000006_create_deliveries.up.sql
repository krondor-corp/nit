-- Each time a thread was handed to an agent, and how: kept with the
-- thread, as part of its record.
CREATE TABLE deliveries (
    id           TEXT PRIMARY KEY NOT NULL,
    thread_id    TEXT NOT NULL REFERENCES threads (id) ON DELETE CASCADE,
    -- stop: given to the agent as it stopped | typed: into its idle
    -- session | started: as the prompt of a new conversation
    how          TEXT NOT NULL,
    delivered_at TEXT NOT NULL
);
