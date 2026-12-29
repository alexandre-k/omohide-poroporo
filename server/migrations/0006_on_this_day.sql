-- "On this day" messages on LINE (see src/on_this_day.rs).

ALTER TABLE subscriber_settings ADD COLUMN notify_memories INTEGER NOT NULL DEFAULT 1;

-- One row per day, written before the message goes out, so that a restart never sends it twice.
CREATE TABLE on_this_day_messages (
    -- The day in Japan, like '2026-12-29'.
    day TEXT PRIMARY KEY,
    -- LINE sends a message with the same key only once.
    retry_key TEXT NOT NULL,
    -- What it takes from the month's messages.
    recipients INTEGER NOT NULL,
    -- NULL: LINE has not confirmed it yet.
    sent_at INTEGER
);
