-- Share links used to have no end. They get the one that new links have: the end of the day in
-- Japan (UTC+9), 30 days after they were made (see expiry in src/routes/shares.rs).
UPDATE share_links
SET expires_at = ((created_at + 32400) / 86400 + 31) * 86400 - 32401
WHERE expires_at IS NULL;
