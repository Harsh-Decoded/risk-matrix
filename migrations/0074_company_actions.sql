-- What a company does with its shares, and what the exchange then does with the futures and options on them.

-- From the exchange's list, only what can change a price, a quantity or a strike. What it means is read from the text.
CREATE TABLE reference.company_action (
    -- the first day on which the share trades without it
    ex_date     date NOT NULL,
    -- as NSE calls the share
    symbol      text NOT NULL,
    purpose     text NOT NULL,
    face_value  numeric(18, 6) CHECK (face_value > 0),
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (ex_date, symbol, purpose)
);

-- Futures and options that went on as another contract, or as the same one with other terms. A strike of the day before
-- can stand for another option from this date on, so nothing may follow a contract over the date without this table.
CREATE TABLE reference.contract_change (
    date         date NOT NULL,
    contract_id  bigint NOT NULL REFERENCES reference.contract,
    became_id    bigint NOT NULL REFERENCES reference.contract,
    -- a quantity of lot_before is one of lot_after now
    lot_before   bigint NOT NULL CHECK (lot_before > 0),
    lot_after    bigint NOT NULL CHECK (lot_after > 0),
    -- what the exchange took off the price of a future for a dividend
    lowered      numeric(18, 6) NOT NULL CHECK (lowered >= 0),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (date, contract_id),
    UNIQUE (date, became_id)
);
CREATE INDEX contract_change_by_contract ON reference.contract_change (contract_id);
CREATE INDEX contract_change_by_became ON reference.contract_change (became_id);

-- What a share was called before. Others go on using the old symbol for some days.
CREATE TABLE reference.former_symbol (
    segment      reference.segment NOT NULL,
    symbol       text NOT NULL,
    contract_id  bigint NOT NULL REFERENCES reference.contract,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (segment, symbol)
);
CREATE INDEX former_symbol_by_contract ON reference.former_symbol (contract_id);
