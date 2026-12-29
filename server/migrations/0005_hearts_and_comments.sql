-- What the family answers to a photo or video (see src/routes/reactions.rs). Never part of a
-- share link.
CREATE TABLE hearts (
    moment_id TEXT NOT NULL REFERENCES moments(id) ON DELETE CASCADE,
    member_id TEXT NOT NULL REFERENCES members(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (moment_id, member_id)
);

CREATE TABLE comments (
    id TEXT PRIMARY KEY,
    moment_id TEXT NOT NULL REFERENCES moments(id) ON DELETE CASCADE,
    member_id TEXT NOT NULL REFERENCES members(id) ON DELETE CASCADE,
    body TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX idx_comments_moment ON comments(moment_id, created_at);

-- kind: 'added' (a new photo, news for everyone), 'comment' or 'hearts' (news for its poster).
-- recipient_id: the only person who sees the news; empty for everyone.
ALTER TABLE notifications ADD COLUMN kind TEXT NOT NULL DEFAULT 'added';
ALTER TABLE notifications ADD COLUMN recipient_id TEXT REFERENCES members(id) ON DELETE CASCADE;
ALTER TABLE notifications ADD COLUMN comment_id TEXT REFERENCES comments(id) ON DELETE CASCADE;

-- All hearts of one photo share one piece of news.
CREATE UNIQUE INDEX idx_notifications_hearts ON notifications(moment_id) WHERE kind = 'hearts';
