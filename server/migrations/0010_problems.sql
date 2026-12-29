-- What is broken right now, so that owners hear of it once (see src/problems.rs).

CREATE TABLE problems (
    -- What it is about: 'drive', 'backup', ... One problem per area at a time.
    area TEXT PRIMARY KEY,
    -- What exactly is wrong with it, like 'drive_refused'.
    problem TEXT NOT NULL,
    since INTEGER NOT NULL,
    -- The last check that found it.
    seen_at INTEGER NOT NULL,
    -- Lasts long enough to matter: shown in the album from here on.
    raised_at INTEGER,
    -- LINE may have delivered a message about it, although it never confirmed one.
    tried_at INTEGER,
    -- LINE accepted the message.
    told_at INTEGER,
    -- Works again. The row stays until LINE has accepted the all-clear.
    fixed_at INTEGER,
    -- For the next message. LINE sends a message with the same key only once.
    retry_key TEXT NOT NULL
);
