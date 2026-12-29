-- Encrypted files in Google Drive (see src/encryption/ and src/storage/gdrive_encryption.rs).
-- No key is ever in the database, which goes to Drive every night.

-- One row for the whole album.
CREATE TABLE drive_encryption (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    -- New files are encrypted.
    enabled INTEGER NOT NULL DEFAULT 0,
    -- An owner asked to bring the files from before in line with `enabled`.
    converting INTEGER NOT NULL DEFAULT 0,
    -- The public part of the key for new files, so that another key is not used by accident.
    recipient TEXT
);
INSERT INTO drive_encryption (id) VALUES (1);

-- No row: the file is stored as it is.
CREATE TABLE drive_encrypted_files (
    drive_id TEXT PRIMARY KEY,
    -- How the file begins. It holds the file's own key, which only the album's key opens.
    header BLOB NOT NULL,
    recipient TEXT NOT NULL,
    -- Of the photo or video itself. Drive only knows the encrypted file.
    mime_type TEXT NOT NULL,
    -- NULL until the file has arrived.
    size_bytes INTEGER,
    md5 TEXT
);

-- Converted copies that did not take the place of the old file yet.
CREATE TABLE drive_conversions (
    old_id TEXT PRIMARY KEY,
    new_id TEXT NOT NULL
);
