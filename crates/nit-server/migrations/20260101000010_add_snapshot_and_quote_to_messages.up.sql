-- Where the worktree was when a message was said: a snapshot, so what
-- changed between two messages is the diff between theirs. And the
-- lines a message quotes, from a snapshot shown to whoever wrote it, so
-- a reply can be about code without starting a thread of its own.
ALTER TABLE messages ADD COLUMN snapshot TEXT;
ALTER TABLE messages ADD COLUMN path TEXT;
ALTER TABLE messages ADD COLUMN line_start INTEGER;
ALTER TABLE messages ADD COLUMN line_end INTEGER;
ALTER TABLE messages ADD COLUMN quote TEXT;
