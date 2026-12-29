-- What clients held at the end of a day, what it was worth, and what it gained. Worked out from the opening positions, the
-- trades and the closing prices of the day, and again whenever one of them changes.

-- The last close of a share is looked for by the share.
DROP INDEX reference.daily_close_by_contract;
CREATE INDEX daily_close_by_contract ON reference.daily_close (contract_id, trade_date);

-- One segment on one day.
CREATE TABLE positions.closing (
    trading_day  date NOT NULL,
    segment      text NOT NULL,
    -- which opening file, trades and prices it was made from. Another text means that it is out of date.
    made_from    text NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (trading_day, segment)
);

CREATE TABLE positions.closing_line (
    trading_day  date NOT NULL,
    segment      text NOT NULL,
    client       text NOT NULL,
    contract_id  bigint NOT NULL REFERENCES reference.contract,
    -- below zero when sold
    quantity     bigint NOT NULL,
    -- on this day
    bought       bigint NOT NULL,
    sold         bigint NOT NULL,
    -- since the start of the month less what was received, in the currency of the contract
    paid         numeric(24, 6) NOT NULL,
    -- empty when nobody knows the end price
    price        numeric(18, 6),
    -- in rupees: of the day, of the day's trades alone, and since the start of the month. Empty when a price is missing.
    day_mtm      numeric(24, 6),
    trades_mtm   numeric(24, 6),
    month_mtm    numeric(24, 6),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (trading_day, client, contract_id),
    FOREIGN KEY (trading_day, segment) REFERENCES positions.closing ON DELETE CASCADE,
    CHECK (num_nulls(day_mtm, trades_mtm, month_mtm) IN (0, 3))
);
CREATE INDEX closing_line_by_segment ON positions.closing_line (trading_day, segment);

-- The sums of the lines, because the history of a year looks at millions of them. What was gained in contracts that have
-- expired is in opening_booked and not in here.
CREATE TABLE positions.client_day (
    trading_day  date NOT NULL,
    segment      text NOT NULL,
    client       text NOT NULL,
    day_mtm      numeric(24, 6) NOT NULL,
    trades_mtm   numeric(24, 6) NOT NULL,
    month_mtm    numeric(24, 6) NOT NULL,
    -- false when a price, a trade or an opening position is known to be missing
    is_complete  boolean NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (trading_day, segment, client),
    FOREIGN KEY (trading_day, segment) REFERENCES positions.closing ON DELETE CASCADE
);
CREATE INDEX client_day_by_client ON positions.client_day (client, trading_day);
