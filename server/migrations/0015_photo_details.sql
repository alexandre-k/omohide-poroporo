-- What the file of a photo or video says about it (see src/details/).

-- Like '京都府 京都市左京区' or 'フランス パリ'.
ALTER TABLE moments ADD COLUMN place TEXT;
-- To two decimals, about a kilometre: enough for a pin on a small map.
ALTER TABLE moments ADD COLUMN latitude REAL;
ALTER TABLE moments ADD COLUMN longitude REAL;
-- The phone or camera, like 'iPhone 15 Pro'.
ALTER TABLE moments ADD COLUMN camera TEXT;
-- Which version of the reader has been through the file. 0: none yet.
ALTER TABLE moments ADD COLUMN details_version INTEGER NOT NULL DEFAULT 0;
