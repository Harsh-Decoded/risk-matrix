-- A day that the broker's file did not open. The file takes the place of such an opening when it comes.
ALTER TABLE positions.opening ADD COLUMN is_own boolean NOT NULL DEFAULT false;

ALTER TYPE day_cycle.job ADD VALUE 'open_from_own';
ALTER TYPE day_cycle.wish ADD VALUE 'open_from_own';
