-- Stocks in the ban period and who holds futures and options in them, and the open interest that leads to a ban.

-- The exchange's list, one row for each day that has one.
CREATE TABLE limits.ban_list (
    trading_day  date PRIMARY KEY,
    -- empty when no stock is banned
    symbols      text[] NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now()
);

-- Stocks that the desk bans by itself, until it takes them off the list.
CREATE TABLE limits.own_ban (
    symbol      text PRIMARY KEY,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);

-- What everybody held when the ban of a stock began, or after the last day that reduced it. A position beyond it is a
-- violation. The three lists belong together: this client, this contract, this quantity.
CREATE TABLE limits.ban_base (
    trading_day  date NOT NULL,
    symbol       text NOT NULL,
    clients      text[] NOT NULL,
    contracts    bigint[] NOT NULL,
    quantities   bigint[] NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (trading_day, symbol),
    CHECK (cardinality(clients) = cardinality(contracts) AND cardinality(clients) = cardinality(quantities))
);

-- Of all exchanges together at the end of a day.
CREATE TABLE limits.open_interest (
    trading_day        date NOT NULL,
    symbol             text NOT NULL,
    -- in futures, as the clearing corporation counts it
    quantity           bigint NOT NULL CHECK (quantity >= 0),
    market_wide_limit  bigint NOT NULL CHECK (market_wide_limit > 0),
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (trading_day, symbol)
);

-- Who gets the clearing corporation's list of clients.
CREATE TYPE limits.member AS ENUM ('clearing', 'trading');

-- What the clearing corporation counts for each client, in futures.
CREATE TABLE limits.delta_open_interest (
    -- the day that the list is of
    trading_day  date NOT NULL,
    member       limits.member NOT NULL,
    -- what the exchange calls the client
    trade_id     text NOT NULL,
    symbol       text NOT NULL,
    -- below zero when sold
    quantity     numeric(20, 4) NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (trading_day, member, trade_id, symbol)
);

-- The files that a change here makes us read again take seconds, so it has a number of its own.
ALTER TABLE limits.list_version ADD COLUMN bans bigint NOT NULL DEFAULT 0;
