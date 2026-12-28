-- Who may use the system, what each person saved for themselves, and the record of every change.

CREATE TYPE access.role AS ENUM ('admin', 'risk_manager', 'operations', 'trader');

CREATE TABLE access.app_user (
    id               integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name             text NOT NULL UNIQUE CHECK (name ~ '^[a-z][a-z0-9._-]{2,31}$'),
    display_name     text NOT NULL CHECK (display_name <> '' AND length(display_name) <= 100),
    role             access.role NOT NULL,
    -- argon2id with its own salt, in the usual text form
    password_hash    text NOT NULL,
    -- in a row, since the last right one
    wrong_passwords  integer NOT NULL DEFAULT 0 CHECK (wrong_passwords >= 0),
    locked_until     timestamptz,
    is_disabled      boolean NOT NULL DEFAULT false,
    signed_in_at     timestamptz,
    -- rises with every change that a person makes, so that two people cannot overwrite each other unknowingly
    version          integer NOT NULL DEFAULT 1,
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now()
);

-- The clients a trader sees. A code may be given before the client list has it, so nothing refers to that list.
CREATE TABLE access.user_client (
    user_id      integer NOT NULL REFERENCES access.app_user,
    client       text NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, client)
);

CREATE TABLE access.session (
    -- SHA-256 of the number in the browser's cookie: who reads this table cannot sign in with it
    token_hash   bytea PRIMARY KEY CHECK (length(token_hash) = 32),
    user_id      integer NOT NULL REFERENCES access.app_user,
    used_at      timestamptz NOT NULL,
    -- the moment at which it ends even when it is in use
    ends_at      timestamptz NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX ON access.session (user_id);

-- What a person set for their own screens, such as the height of the rows.
CREATE TABLE access.preference (
    user_id      integer NOT NULL REFERENCES access.app_user,
    key          text NOT NULL,
    value        jsonb NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, key)
);

CREATE TABLE access.layout (
    id               integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    table_name       text NOT NULL,
    name             text NOT NULL,
    owner_id         integer NOT NULL REFERENCES access.app_user,
    is_shared        boolean NOT NULL,
    -- what everybody starts with who did not choose another one
    is_for_everyone  boolean NOT NULL CHECK (is_shared OR NOT is_for_everyone),
    -- only the screens know what is in it
    body             jsonb NOT NULL,
    updated_by       text NOT NULL,
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    UNIQUE (owner_id, table_name, name)
);
CREATE UNIQUE INDEX one_layout_for_everyone ON access.layout (table_name) WHERE is_for_everyone;

CREATE TABLE access.chosen_layout (
    user_id      integer NOT NULL REFERENCES access.app_user,
    table_name   text NOT NULL,
    layout_id    integer NOT NULL REFERENCES access.layout ON DELETE CASCADE,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, table_name)
);

-- The record of who did what. No updated_at, because an entry never changes.
CREATE TABLE access.audit_entry (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    created_at   timestamptz NOT NULL DEFAULT now(),
    -- the name at that time. Empty when nobody was signed in and no such user exists
    user_name    text,
    -- of the browser. Empty when it was done on the server itself
    address      text,
    -- a name that never changes, such as limit.changed
    action       text NOT NULL,
    -- what was changed, such as the code of a client
    subject      text NOT NULL,
    before       jsonb,
    after        jsonb,
    -- finds the lines of the logs that belong to it
    trace_id     text
);
CREATE INDEX ON access.audit_entry (user_name, id);
CREATE INDEX ON access.audit_entry (action, id);
CREATE INDEX ON access.audit_entry (created_at);

CREATE FUNCTION access.refuse_change() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'entries of the audit record are never changed or deleted';
END $$;
CREATE TRIGGER never_changed BEFORE UPDATE OR DELETE OR TRUNCATE ON access.audit_entry
    FOR EACH STATEMENT EXECUTE FUNCTION access.refuse_change();
