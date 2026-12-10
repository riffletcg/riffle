-- The collection: the lots a person holds, where they keep them, their binders, and the
-- books whose transactions say how many copies of each lot they hold. Every table but the
-- entries is synced from the person's devices, sealed unless they let the service read rows
-- of its kind. A readable row has the columns, and the meaning, of the platform's private
-- dataset of the same name, with the row's id in `row_id`.

SELECT kernel.install_rate_counters();
SELECT kernel.install_changes();

CREATE TABLE holdings (
    space_id uuid NOT NULL,
    row_id text NOT NULL,
    version integer NOT NULL,
    number bigint NOT NULL,
    updated_at timestamptz NOT NULL,
    key_id text,
    ciphertext text,
    product_id text,
    market text CHECK (market IN ('paper', 'mtgo', 'arena')),
    finish text,
    lang text,
    condition_scale text,
    condition text,
    grader text,
    grade text,
    cert text,
    serial text,
    proxy boolean,
    signed boolean,
    altered boolean,
    misprint boolean,
    location_id text,
    lent_to text,
    lent_at timestamptz,
    note text,
    source text CHECK (source IN ('scan_session', 'import', 'opening', 'hand')),
    created_at timestamptz,
    emptied_at timestamptz,
    PRIMARY KEY (space_id, row_id)
);
SELECT kernel.synced('holdings', ARRAY['market', 'proxy', 'source', 'created_at']);

CREATE TABLE locations (
    space_id uuid NOT NULL,
    row_id text NOT NULL,
    version integer NOT NULL,
    number bigint NOT NULL,
    updated_at timestamptz NOT NULL,
    key_id text,
    ciphertext text,
    parent_id text,
    name text,
    kind text CHECK (kind IN ('box', 'shelf', 'binder', 'deck', 'other')),
    PRIMARY KEY (space_id, row_id)
);
SELECT kernel.synced('locations', ARRAY['name', 'kind']);

CREATE TABLE binders (
    space_id uuid NOT NULL,
    row_id text NOT NULL,
    version integer NOT NULL,
    number bigint NOT NULL,
    updated_at timestamptz NOT NULL,
    key_id text,
    ciphertext text,
    name text,
    visibility text CHECK (visibility IN ('private', 'friends', 'public')),
    open_to_trade boolean,
    PRIMARY KEY (space_id, row_id)
);
SELECT kernel.synced('binders', ARRAY['name', 'visibility', 'open_to_trade']);

CREATE TABLE binder_holdings (
    space_id uuid NOT NULL,
    row_id text NOT NULL,
    version integer NOT NULL,
    number bigint NOT NULL,
    updated_at timestamptz NOT NULL,
    key_id text,
    ciphertext text,
    binder_id text,
    holding_id text,
    PRIMARY KEY (space_id, row_id)
);
SELECT kernel.synced('binder_holdings', ARRAY['binder_id', 'holding_id']);

CREATE TABLE ledger_accounts (
    space_id uuid NOT NULL,
    row_id text NOT NULL,
    version integer NOT NULL,
    number bigint NOT NULL,
    updated_at timestamptz NOT NULL,
    key_id text,
    ciphertext text,
    name text,
    type text CHECK (type IN ('cash', 'inventory', 'fees', 'income', 'expense', 'gains', 'exchange',
        'counterparty', 'unknown_source', 'equity')),
    currency text,
    PRIMARY KEY (space_id, row_id)
);
SELECT kernel.synced('ledger_accounts', ARRAY['name', 'type']);

CREATE TABLE ledger_transactions (
    space_id uuid NOT NULL,
    row_id text NOT NULL,
    version integer NOT NULL,
    number bigint NOT NULL,
    updated_at timestamptz NOT NULL,
    key_id text,
    ciphertext text,
    date date,
    kind text CHECK (kind IN ('acquire', 'dispose', 'trade', 'fee', 'split', 'merge', 'adjust', 'transfer',
        'opening_balance')),
    note text,
    source text,
    recorded_at timestamptz,
    PRIMARY KEY (space_id, row_id)
);
SELECT kernel.synced('ledger_transactions', ARRAY['kind']);

-- The lines of a readable transaction. A lot holds as many copies as its lines add up to.
CREATE TABLE ledger_entries (
    space_id uuid NOT NULL,
    transaction_id text NOT NULL,
    line smallint NOT NULL,
    account_id text,
    amount numeric(18, 6),
    currency text,
    holding_id text,
    qty integer,
    unit_cost numeric(18, 6),
    cost_currency text,
    acquired_on date,
    PRIMARY KEY (space_id, transaction_id, line),
    FOREIGN KEY (space_id, transaction_id) REFERENCES ledger_transactions ON DELETE CASCADE
);
CREATE INDEX ON ledger_entries (space_id, holding_id);
SELECT kernel.owned_by_space('ledger_entries');
