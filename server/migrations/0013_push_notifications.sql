-- Notifications from the album itself (see src/push/mod.rs).

CREATE TABLE push_subscriptions (
    -- Random. The phone sends it back to say that a notification arrived.
    id TEXT PRIMARY KEY,
    -- Logging out ends it. So does restoring a backup, which holds no sessions.
    session_id TEXT NOT NULL UNIQUE REFERENCES sessions(id_hash) ON DELETE CASCADE,
    member_id TEXT NOT NULL REFERENCES members(id) ON DELETE CASCADE,
    endpoint TEXT NOT NULL UNIQUE,
    p256dh TEXT NOT NULL,
    auth TEXT NOT NULL,
    -- The public key of this server that the phone subscribed with.
    server_key TEXT NOT NULL,
    -- When the oldest notification went out that the phone has not confirmed. NULL: none.
    -- 0: the phone has never confirmed one.
    unconfirmed_since INTEGER DEFAULT 0
);

CREATE INDEX idx_push_subscriptions_member ON push_subscriptions(member_id);

-- Who was already taken care of for a day's "on this day" message, so that nobody gets it twice.
CREATE TABLE on_this_day_pushes (
    -- The day in Japan, like '2026-12-29'.
    day TEXT NOT NULL,
    member_id TEXT NOT NULL REFERENCES members(id) ON DELETE CASCADE,
    -- 1: the album's own notification reached them, 0: they need a LINE message.
    reached INTEGER NOT NULL,
    PRIMARY KEY (day, member_id)
);
