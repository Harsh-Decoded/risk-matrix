-- The order systems that intake reads, so that core can tell when the trades of one are missing.

CREATE TABLE trades.source (
    name         text PRIMARY KEY,
    -- the code of the segment that all its trades are in
    segment      text NOT NULL,
    trading_day  date NOT NULL,
    -- why the trades of that day cannot be read. Empty when they can, or when the segment has not opened yet.
    problem      text,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now()
);
