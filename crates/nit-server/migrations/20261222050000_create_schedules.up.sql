-- A schedule made while nit runs, by a profile's standing worker or by
-- its person, beside the ones the config declares. It is said to the
-- profile's standing worker when it is due: by `cron`, again and again,
-- or once at `at` (UTC), after which it is gone.
CREATE TABLE schedules (
    profile    TEXT NOT NULL,
    name       TEXT NOT NULL,
    cron       TEXT,
    at         TEXT,
    prompt     TEXT NOT NULL,
    created_at TEXT NOT NULL,
    PRIMARY KEY (profile, name),
    CHECK ((cron IS NULL) != (at IS NULL))
);
