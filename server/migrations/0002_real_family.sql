-- The family now comes from FAMILY_MEMBERS (see src/family.rs), synced on every start.
-- retired: no longer in FAMILY_MEMBERS, kept because photos or a LINE account belong to the row.
ALTER TABLE members ADD COLUMN retired INTEGER NOT NULL DEFAULT 0;
ALTER TABLE members ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0;

-- Take out the sample family that earlier versions inserted; only those rows have @chen.family
-- addresses. A real person may have joined as one of them and uploaded photos. Such a row stays,
-- nameless and retired, until its LINE account picks a real member (db::claim_member).

-- A photo tagged only with rows that go away moves to its author's album.
INSERT OR IGNORE INTO moment_people (moment_id, member_id)
SELECT m.id, m.author_id
FROM moments m
WHERE NOT EXISTS (
    SELECT 1
    FROM moment_people mp
    JOIN members p ON p.id = mp.member_id
    WHERE mp.moment_id = m.id
      AND NOT (p.email LIKE '%@chen.family' AND p.line_user_id IS NULL)
);

UPDATE notifications SET target_label = '家族'
WHERE EXISTS (SELECT 1 FROM members WHERE email LIKE '%@chen.family');

-- Deleting a member cascades to its moments, so anything with uploads is kept whatever its state.
DELETE FROM members
WHERE email LIKE '%@chen.family'
  AND line_user_id IS NULL
  AND id NOT IN (SELECT author_id FROM moments)
  AND id NOT IN (SELECT member_id FROM uploads);

UPDATE members
SET short_name = '家族', full_name = '家族', email = '', retired = 1
WHERE email LIKE '%@chen.family';
