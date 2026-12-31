-- How a name that is not written in kana is read, in hiragana. Empty when nobody gave it, and for
-- names that say it themselves.
ALTER TABLE members ADD COLUMN reading TEXT NOT NULL DEFAULT '';
-- Where the album lists the person (see src/reading.rs), filled in with every start. Not
-- `sort_order`: that decides in whose Drive folder a photo of several people is kept, and a new
-- order there would move files.
ALTER TABLE members ADD COLUMN sort_key TEXT NOT NULL DEFAULT '';
