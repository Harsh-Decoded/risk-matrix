-- What a day's margins came to: the highest of each client, and all of them at a few moments.

CREATE TABLE margin.peak (
    trading_day  date NOT NULL,
    client       text NOT NULL,
    -- the code of a segment, or ALL for the client's segments together
    segment      text NOT NULL,
    margin       numeric(20, 2) NOT NULL CHECK (margin > 0),
    reached_at   timestamptz NOT NULL,
    -- false when something was missing at that moment, so the margin was too low
    is_complete  boolean NOT NULL,
    -- the SPAN file it was calculated with, for one segment that has such files
    file_name    text,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (trading_day, client, segment)
);

CREATE TYPE margin.sample_kind AS ENUM ('random', 'close');

-- The moments are drawn once for a day and stay the same when the program starts again.
CREATE TABLE margin.sample (
    trading_day  date NOT NULL,
    number       smallint NOT NULL CHECK (number > 0),
    kind         margin.sample_kind NOT NULL,
    planned_for  timestamptz NOT NULL,
    -- empty in the past means missed
    taken_at     timestamptz,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (trading_day, number)
);

-- Only clients that had a position in a segment that was trading or closing.
CREATE TABLE margin.sample_margin (
    trading_day  date NOT NULL,
    number       smallint NOT NULL,
    client       text NOT NULL,
    segment      text NOT NULL,
    -- below zero when bought options are worth more than the risk. It then counts as zero in the total.
    span         numeric(20, 2) NOT NULL,
    exposure     numeric(20, 2) NOT NULL,
    -- what MCX adds
    additional   numeric(20, 2) NOT NULL,
    tender       numeric(20, 2) NOT NULL,
    cash         numeric(20, 2) NOT NULL,
    -- in no total
    delivery     numeric(20, 2) NOT NULL,
    is_complete  boolean NOT NULL,
    file_name    text,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (trading_day, number, client, segment),
    FOREIGN KEY (trading_day, number) REFERENCES margin.sample
);
