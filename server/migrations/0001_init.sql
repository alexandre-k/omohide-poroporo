-- Single-family schema for omohide-poroporo

CREATE TABLE IF NOT EXISTS members (
    id TEXT PRIMARY KEY,
    line_user_id TEXT UNIQUE,
    short_name TEXT NOT NULL,
    full_name TEXT NOT NULL,
    email TEXT NOT NULL DEFAULT '',
    role TEXT NOT NULL DEFAULT 'member' CHECK (role IN ('owner', 'member')),
    avatar_url TEXT NOT NULL DEFAULT '',
    cover_url TEXT NOT NULL DEFAULT '',
    can_login INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS sessions (
    id_hash TEXT PRIMARY KEY,
    member_id TEXT REFERENCES members(id) ON DELETE CASCADE,
    line_user_id TEXT NOT NULL,
    line_display_name TEXT NOT NULL DEFAULT '',
    line_picture_url TEXT NOT NULL DEFAULT '',
    expires_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sessions_expires_at ON sessions(expires_at);

CREATE TABLE IF NOT EXISTS uploads (
    id TEXT PRIMARY KEY,
    member_id TEXT NOT NULL REFERENCES members(id) ON DELETE CASCADE,
    backend TEXT NOT NULL CHECK (backend IN ('gdrive', 's3')),
    object_key TEXT NOT NULL,
    thumb_object_key TEXT,
    mime_type TEXT NOT NULL,
    thumb_mime_type TEXT,
    size_bytes INTEGER NOT NULL DEFAULT 0,
    media_type TEXT NOT NULL CHECK (media_type IN ('photo', 'video')),
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'uploaded', 'committed')),
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS moments (
    id TEXT PRIMARY KEY,
    author_id TEXT NOT NULL REFERENCES members(id) ON DELETE CASCADE,
    media_type TEXT NOT NULL CHECK (media_type IN ('photo', 'video')),
    duration_sec INTEGER,
    title TEXT NOT NULL,
    caption TEXT NOT NULL,
    storage_backend TEXT NOT NULL CHECK (storage_backend IN ('gdrive', 's3')),
    object_key TEXT NOT NULL,
    thumb_object_key TEXT,
    mime_type TEXT NOT NULL,
    captured_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_moments_created_at ON moments(created_at DESC);

CREATE TABLE IF NOT EXISTS moment_people (
    moment_id TEXT NOT NULL REFERENCES moments(id) ON DELETE CASCADE,
    member_id TEXT NOT NULL REFERENCES members(id) ON DELETE CASCADE,
    PRIMARY KEY (moment_id, member_id)
);

CREATE INDEX IF NOT EXISTS idx_moment_people_member ON moment_people(member_id);

CREATE TABLE IF NOT EXISTS notifications (
    id TEXT PRIMARY KEY,
    moment_id TEXT REFERENCES moments(id) ON DELETE CASCADE,
    author_id TEXT NOT NULL REFERENCES members(id) ON DELETE CASCADE,
    target_label TEXT NOT NULL,
    media_label TEXT NOT NULL,
    thumbnail_url TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_notifications_created_at ON notifications(created_at DESC);

CREATE TABLE IF NOT EXISTS notification_reads (
    notification_id TEXT NOT NULL REFERENCES notifications(id) ON DELETE CASCADE,
    member_id TEXT NOT NULL REFERENCES members(id) ON DELETE CASCADE,
    read_at INTEGER NOT NULL,
    PRIMARY KEY (notification_id, member_id)
);

CREATE TABLE IF NOT EXISTS album_subscriptions (
    subscriber_member_id TEXT NOT NULL REFERENCES members(id) ON DELETE CASCADE,
    album_member_id TEXT NOT NULL REFERENCES members(id) ON DELETE CASCADE,
    enabled INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (subscriber_member_id, album_member_id)
);

CREATE TABLE IF NOT EXISTS subscriber_settings (
    member_id TEXT PRIMARY KEY REFERENCES members(id) ON DELETE CASCADE,
    enabled INTEGER NOT NULL DEFAULT 1,
    notify_line INTEGER NOT NULL DEFAULT 1,
    notify_ntfy INTEGER NOT NULL DEFAULT 1,
    role_label TEXT NOT NULL DEFAULT 'メンバー · 通知オン'
);

CREATE TABLE IF NOT EXISTS share_links (
    token TEXT PRIMARY KEY,
    scope TEXT NOT NULL CHECK (scope IN ('album', 'moment', 'bundle')),
    target_ids_json TEXT NOT NULL,
    created_by TEXT NOT NULL REFERENCES members(id) ON DELETE CASCADE,
    expires_at INTEGER,
    revoked_at INTEGER,
    created_at INTEGER NOT NULL
);
