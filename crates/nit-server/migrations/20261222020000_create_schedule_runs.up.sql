-- A profile's schedule says its prompt to the profile's standing worker
-- when it is due. The daemon looks more than once a minute, and two
-- looks (or two daemons' jobs) may find the same minute due: a run is
-- whoever inserts its row, so each due time is said once.
CREATE TABLE schedule_runs (
    profile  TEXT NOT NULL,
    schedule TEXT NOT NULL,
    -- The minute it was due, as the host's clock had it: 2026-12-22T06:00
    due      TEXT NOT NULL,
    ran_at   TEXT NOT NULL,
    PRIMARY KEY (profile, schedule, due)
);
