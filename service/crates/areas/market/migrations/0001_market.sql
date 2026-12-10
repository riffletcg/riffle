-- The market: a read-only copy of the market dataset of the releases (currencies, vendors,
-- prices, and exchange rates), loaded the way the catalog is, and the price alerts people's
-- devices sync, which the service reads only where their owner let it.

SELECT kernel.install_rate_counters();
SELECT kernel.install_releases();
SELECT kernel.install_changes();

CREATE TABLE currencies (
    release text NOT NULL,
    currency text NOT NULL,
    name text NOT NULL,
    kind text NOT NULL,
    game_id text,
    PRIMARY KEY (release, currency)
) PARTITION BY LIST (release);

CREATE TABLE vendors (
    release text NOT NULL,
    vendor text NOT NULL,
    name text NOT NULL,
    market text NOT NULL,
    currency text NOT NULL,
    source text NOT NULL,
    attribution text NOT NULL,
    -- Whether Riffle may be paid when someone buys through the vendor's link, which is said
    -- beside every price of theirs.
    affiliate boolean NOT NULL,
    PRIMARY KEY (release, vendor)
) PARTITION BY LIST (release);

CREATE TABLE prices (
    release text NOT NULL,
    game_id text NOT NULL,
    date date NOT NULL,
    vendor text NOT NULL,
    product_id text NOT NULL,
    finish text NOT NULL,
    lang text NOT NULL,
    condition_scale text NOT NULL,
    condition text NOT NULL,
    currency text NOT NULL,
    kind text NOT NULL,
    price numeric(18, 6) NOT NULL,
    qty integer
) PARTITION BY LIST (release);
CREATE INDEX ON prices (release, game_id, product_id, date);

CREATE TABLE rates (
    release text NOT NULL,
    date date NOT NULL,
    from_currency text NOT NULL,
    to_currency text NOT NULL,
    rate numeric(18, 8) NOT NULL,
    source text NOT NULL,
    PRIMARY KEY (release, date, from_currency, to_currency)
) PARTITION BY LIST (release);

SELECT kernel.release_table('market', tbl)
FROM unnest(ARRAY['currencies', 'vendors', 'prices', 'rates']::regclass[]) AS tbl;

-- A price a person waits for: a product's price, in a currency and a finish, at or below an
-- amount, at any vendor or at one.
CREATE TABLE price_alerts (
    space_id uuid NOT NULL,
    row_id text NOT NULL,
    version integer NOT NULL,
    number bigint NOT NULL,
    updated_at timestamptz NOT NULL,
    key_id text,
    ciphertext text,
    game_id text,
    product_id text,
    finish text,
    currency text,
    below numeric(18, 6) CHECK (below > 0),
    vendor text,
    PRIMARY KEY (space_id, row_id)
);
SELECT kernel.synced('price_alerts', ARRAY['game_id', 'product_id', 'currency', 'below']);
GRANT SELECT ON price_alerts TO riffle_relay;
CREATE POLICY alerting ON price_alerts FOR SELECT TO riffle_relay USING (key_id IS NULL);

-- The newest day of prices each alert was met on and told of, so it is told once a day at
-- most, and not again for the same day's prices.
CREATE TABLE alerts_noticed (
    space_id uuid NOT NULL,
    alert_id text NOT NULL,
    noticed_on date NOT NULL,
    PRIMARY KEY (space_id, alert_id)
);
SELECT kernel.owned_by_space('alerts_noticed');
GRANT SELECT, INSERT, UPDATE ON alerts_noticed TO riffle_relay;
CREATE POLICY alerting ON alerts_noticed TO riffle_relay USING (true) WITH CHECK (true);
