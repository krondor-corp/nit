-- A message for Telegram longer than it takes in one is sent in parts.
-- `progress` is how many parts of a row have been sent, so a row that
-- failed partway is taken up again at the part that failed, and what
-- was already sent is not sent twice.
ALTER TABLE outbox ADD COLUMN progress INTEGER NOT NULL DEFAULT 0;
