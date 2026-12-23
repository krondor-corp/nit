-- A profile's standing worker is talked to through a Telegram bot, which
-- the daemon asks for what was sent to it. Telegram gives each update a
-- number and sends it again until a later one is asked for, so the last
-- one taken in is kept here, per profile: a daemon that stops between
-- taking a message in and asking for the next does not take it twice.
CREATE TABLE telegram_cursors (
    profile   TEXT PRIMARY KEY NOT NULL,
    update_id INTEGER NOT NULL
);
