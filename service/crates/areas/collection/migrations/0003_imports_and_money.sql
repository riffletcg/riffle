-- The collection files a person imported, each of their rows with what it was matched to,
-- and the money on a transaction's lines as the core's sync contract gives it
-- (`core/contracts/sync/README.md`). Imports and their rows are synced and versioned as the
-- other kinds are, sealed unless their owner lets the service read rows of their kind.

CREATE TABLE imports (
    space_id uuid NOT NULL,
    row_id text NOT NULL,
    version integer NOT NULL,
    number bigint NOT NULL,
    updated_at timestamptz NOT NULL,
    key_id text,
    ciphertext text,
    game text,
    layout text,
    file_name text,
    sha256 text CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    bytes bigint CHECK (bytes >= 0),
    imported_at timestamptz,
    release text,
    problems jsonb CHECK (jsonb_typeof(problems) = 'array'),
    rerun_at timestamptz,
    undone_at timestamptz,
    PRIMARY KEY (space_id, row_id)
);
SELECT kernel.synced('imports', ARRAY['game', 'layout', 'sha256', 'bytes', 'imported_at']);

CREATE TABLE import_rows (
    space_id uuid NOT NULL,
    row_id text NOT NULL,
    version integer NOT NULL,
    number bigint NOT NULL,
    updated_at timestamptz NOT NULL,
    key_id text,
    ciphertext text,
    import_id text,
    row integer CHECK (row > 0),
    status text CHECK (status IN ('matched', 'ambiguous', 'unmatched', 'unreadable', 'other_game')),
    raw jsonb CHECK (jsonb_typeof(raw) = 'object'),
    problems jsonb CHECK (jsonb_typeof(problems) = 'array'),
    item_id text,
    product_id text,
    method text CHECK (method IN ('external_id', 'set_and_number', 'name')),
    alternatives jsonb CHECK (jsonb_typeof(alternatives) = 'array'),
    transaction_id text,
    PRIMARY KEY (space_id, row_id)
);
SELECT kernel.synced('import_rows', ARRAY['import_id', 'row', 'status']);

-- A transaction names the scan or the import that wrote it. A sealed one names neither.
ALTER TABLE ledger_transactions
    ADD COLUMN scan_id text,
    ADD COLUMN import_id text,
    ADD CONSTRAINT sealed_names_nothing CHECK (key_id IS NULL OR (scan_id IS NULL AND import_id IS NULL));

-- A line's cost per copy is its amount over its quantity, so it is no longer stored; no
-- release of the service has kept one. A line's money may also be fixed in the space's home
-- currency, at a rate as wide as the core reads one: twelve whole digits and eight places.
ALTER TABLE ledger_entries
    DROP COLUMN unit_cost,
    DROP COLUMN cost_currency,
    ADD COLUMN basis_home numeric(18, 6),
    ADD COLUMN home_currency text,
    ADD COLUMN rate numeric(20, 8),
    ADD COLUMN rate_source text,
    ADD COLUMN rate_date date,
    ADD COLUMN acquired_in text;
