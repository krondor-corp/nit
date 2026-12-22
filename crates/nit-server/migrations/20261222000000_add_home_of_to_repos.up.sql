-- A profile's standing worker sits in a directory of the profile's own,
-- its home, which nit knows beside the repos by the profile's name. A
-- home is not a checkout: nit makes no worktree in it, takes no snapshot
-- of it and never removes it. `home_of` is the profile whose home a row
-- is; NULL for a repo.
ALTER TABLE repos ADD COLUMN home_of TEXT;
