-- A file that is gone is not shared any more either, whichever way it was deleted.
CREATE TRIGGER forget_viewable_file AFTER DELETE ON drive_encrypted_files
BEGIN
    DELETE FROM drive_viewable_files WHERE drive_id = OLD.drive_id;
END;
DELETE FROM drive_viewable_files WHERE drive_id NOT IN (SELECT drive_id FROM drive_encrypted_files);
