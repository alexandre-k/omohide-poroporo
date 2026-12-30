-- The last check that an owner asked for (see src/storage/gdrive_check.rs). Kept, so that it goes
-- on after a restart and its result can be read later.

-- One row at most.
CREATE TABLE encryption_check (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    -- Every photo and video, not only some of them.
    everything INTEGER NOT NULL,
    started_at INTEGER NOT NULL,
    -- NULL: it is running.
    finished_at INTEGER,
    -- What was found. NULL: not looked at yet.
    keys TEXT,
    backup TEXT,
    -- The day of the database copy that was looked at.
    backup_day TEXT
);

-- By post and not by file: the file changes when it is encrypted meanwhile.
CREATE TABLE encryption_checked_files (
    moment_id TEXT PRIMARY KEY,
    -- NULL: not looked at yet.
    found TEXT,
    -- How often Drive did not hand it over.
    tries INTEGER NOT NULL DEFAULT 0
);
