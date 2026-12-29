-- The keys that open the encrypted files (see src/storage/gdrive_keys.rs), locked with the key
-- in DRIVE_ENCRYPTION_KEY. Changing that key locks this one row anew and touches no photo.

-- One row at most: none until encryption is first used.
CREATE TABLE drive_album_keys (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    locked BLOB NOT NULL,
    -- The public part of the key that it is locked with.
    locked_with TEXT NOT NULL,
    -- The same in Drive, so that the photos can be opened without this database.
    drive_id TEXT NOT NULL
);

-- With encryption on, older files are now encrypted without being asked.
-- `converting` stays set until the last one is done.
UPDATE drive_encryption SET converting = 1 WHERE enabled = 1;
