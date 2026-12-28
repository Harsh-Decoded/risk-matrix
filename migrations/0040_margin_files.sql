-- The exchanges' margin files that the calculations read. The files themselves lie packed in the files volume, one for
-- each content.

CREATE TABLE margin.day_file (
    kind          text NOT NULL,
    made_on       date NOT NULL,
    -- the exchanges make some files several times a day, and later ones have a higher number
    edition       smallint NOT NULL CHECK (edition >= 0),
    file_name     text NOT NULL,
    content_hash  text NOT NULL,
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (kind, made_on, edition)
);
CREATE INDEX day_file_by_day ON margin.day_file (made_on);
