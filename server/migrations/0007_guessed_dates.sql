-- 1: the date comes from the file, which can be a later copy, and not from the camera.
-- Good enough to sort by, not to be remembered by.
ALTER TABLE moments ADD COLUMN date_is_guess INTEGER NOT NULL DEFAULT 0;
