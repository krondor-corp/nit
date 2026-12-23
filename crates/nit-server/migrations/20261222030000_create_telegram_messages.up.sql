-- A reply on Telegram names the message it answers by its number in the
-- chat. nit keeps which thread each message in a profile's chat belongs
-- to (what its person wrote, and what its bot said), so the bot's answer
-- can be sent as a reply to what it answers, and a reply to one of the
-- bot's messages is said in that message's thread, not the main one.
CREATE TABLE telegram_messages (
    profile    TEXT NOT NULL,
    -- Telegram's number for the message, in the profile's chat.
    message_id INTEGER NOT NULL,
    thread_id  TEXT NOT NULL REFERENCES threads (id) ON DELETE CASCADE,
    -- 1: the person wrote it. 0: the bot said it.
    by_person  INTEGER NOT NULL,
    PRIMARY KEY (profile, message_id)
);

CREATE INDEX telegram_messages_thread ON telegram_messages (thread_id, message_id);
