-- Family devices may load encrypted photos and videos from Google Drive themselves (see
-- src/storage/gdrive_direct_reading.rs).

-- One row for the whole album.
CREATE TABLE direct_reading (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    -- Whose devices: 'off', 'owners' to try it out, or 'everyone'.
    allowed_for TEXT NOT NULL DEFAULT 'off'
        CHECK (allowed_for IN ('off', 'owners', 'everyone'))
);
INSERT INTO direct_reading (id) VALUES (1);

-- The files in Drive that the second, view-only Google account can see: one by one, encrypted
-- photos and videos only, never a folder.
CREATE TABLE drive_viewable_files (
    drive_id TEXT NOT NULL,
    -- The address of that account.
    viewer TEXT NOT NULL,
    PRIMARY KEY (drive_id, viewer)
);
