-- A load tells the running programs of all its files at once, at its end. When it breaks off before, this stays true, and
-- the next load does it although it finds no new file.
ALTER TABLE reference.data_version ADD COLUMN is_behind boolean NOT NULL DEFAULT false;
