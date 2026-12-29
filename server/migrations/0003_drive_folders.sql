-- What the server made and filed in Google Drive (see src/storage/gdrive_album.rs). Unused with S3.
-- Drive ids are written down before the thing is created, so a lost answer never makes a second one.

-- key: 'album', 'person/<member id>', 'person/<member id>/2026-12', 'app/...'
CREATE TABLE drive_folders (
    key TEXT PRIMARY KEY,
    drive_id TEXT NOT NULL,
    name TEXT NOT NULL
);

-- Where a photo, thumbnail or shortcut was last put. No row: not filed yet.
CREATE TABLE drive_files (
    drive_id TEXT PRIMARY KEY,
    folder_key TEXT NOT NULL,
    name TEXT
);

-- No reference to moments: the row is needed after the moment is gone, to delete the shortcut.
CREATE TABLE drive_shortcuts (
    moment_id TEXT NOT NULL,
    member_id TEXT NOT NULL,
    drive_id TEXT NOT NULL,
    PRIMARY KEY (moment_id, member_id)
);

-- Files of deleted moments that Drive did not delete at once.
CREATE TABLE drive_pending_deletes (
    drive_id TEXT PRIMARY KEY
);

-- The Drive id each upload was given, by the key it had before it arrived.
CREATE TABLE drive_uploads (
    object_key TEXT PRIMARY KEY,
    drive_id TEXT NOT NULL
);
