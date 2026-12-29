-- The album keeps the list of the family itself (see src/routes/family.rs). FAMILY_MEMBERS is
-- only read as long as there is no row here (see db::prepare_family).
CREATE TABLE family_list (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    kept_here_since INTEGER NOT NULL
);

-- An owner took this person off the list in the album. Unlike the people who once left
-- FAMILY_MEMBERS (`retired` alone), their LINE account cannot join again under another name.
ALTER TABLE members ADD COLUMN removed_at INTEGER;
