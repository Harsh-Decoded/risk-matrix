-- The margins of all segments of a client are kept at every moment of a day, because the funds stand for all of them. Of
-- the ones that neither traded nor closed at the moment, this is false: the clearing corporations do not look at them then.
ALTER TABLE margin.sample_margin ADD COLUMN was_open boolean NOT NULL DEFAULT true;
ALTER TABLE margin.sample_margin ALTER COLUMN was_open DROP DEFAULT;
