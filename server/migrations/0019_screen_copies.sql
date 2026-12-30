-- A photo in the size of a screen, to look at. The original is several times as large, and is only
-- needed for saving, zooming in and very large screens. NULL: nobody has made one yet, or the
-- original is small enough.
ALTER TABLE moments ADD COLUMN screen_object_key TEXT;
