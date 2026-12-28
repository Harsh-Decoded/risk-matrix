-- A client of whom nothing can be calculated has a peak of zero that is marked as incomplete.
ALTER TABLE margin.peak DROP CONSTRAINT peak_margin_check, ADD CONSTRAINT peak_margin_check CHECK (margin >= 0);
-- The content of the SPAN file. A corrected file can have the name of the one before.
ALTER TABLE margin.peak ADD COLUMN file_hash text;
