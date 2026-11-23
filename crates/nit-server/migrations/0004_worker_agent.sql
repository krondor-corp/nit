-- A worker runs one of the machine's agents, by name: the one its spawn
-- named, else the repo's, else the default, recorded once it is known.
-- A spawn no longer carries a command of its own.
ALTER TABLE workers ADD COLUMN agent TEXT;
ALTER TABLE workers DROP COLUMN command;
