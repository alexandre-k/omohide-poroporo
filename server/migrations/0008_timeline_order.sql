-- The timeline goes by the date a photo was taken. Ascending, so that reading it backwards also
-- gives photos of the same second in the order the timeline needs (newest rowid first).
CREATE INDEX idx_moments_captured_at ON moments(captured_at);
