-- The backup writes what it did into the same list as the day cycle, with a login of its own.
ALTER TYPE day_cycle.job ADD VALUE 'backup';
ALTER TYPE day_cycle.job ADD VALUE 'restore_test';
