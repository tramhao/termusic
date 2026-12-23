ALTER TABLE tracks_metadata ADD COLUMN disc_number INTEGER;
ALTER TABLE tracks_metadata ADD COLUMN track_number INTEGER;
-- Distinguish migrated rows from files scanned but genuinely missing both tags.
ALTER TABLE tracks_metadata ADD COLUMN numbers_scanned INTEGER NOT NULL DEFAULT 0;
