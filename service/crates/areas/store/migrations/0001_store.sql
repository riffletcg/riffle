-- The store area: a store's public page, the accounts that run it with its owner, the stock
-- it publishes from its collection, and the cards its buylist takes.
--
-- A store is a business space. For now a space is one account's own, so a store is opened by
-- the account whose space it is, and its staff are other accounts it names. The store's
-- collection stays sealed like any other: its devices publish here what is for sale and at
-- what price, never the books behind it. Anyone may read a store whose page moderation shows,
-- with its stock and its buylist; only its owner and staff see it otherwise, or change it.

SELECT kernel.install_idempotency();
SELECT kernel.install_rate_counters();

CREATE TABLE stores (
    -- The business space the store is: the space of the account that opened it.
    store_id uuid PRIMARY KEY,
    owner_id uuid NOT NULL UNIQUE,
    name text NOT NULL CHECK (char_length(name) <= 100),
    about text NOT NULL CHECK (char_length(about) <= 4000),
    city text NOT NULL CHECK (char_length(city) <= 100),
    region text CHECK (char_length(region) BETWEEN 1 AND 100),
    -- An ISO 3166-1 alpha-2 code.
    country text NOT NULL CHECK (country ~ '^[A-Z]{2}$'),
    -- Where the store is, for a device to measure its distance from: the device's own place
    -- never leaves it.
    latitude double precision CHECK (latitude BETWEEN -90 AND 90),
    longitude double precision CHECK (longitude BETWEEN -180 AND 180),
    -- An ISO 4217 code: what the stock is priced in and the buylist pays in.
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    -- The vendor in the market data whose sell prices the buylist's percentages are of.
    buylist_vendor text CHECK (char_length(buylist_vendor) BETWEEN 1 AND 100),
    -- What moderation says of the page: shown, held for the check, or hidden by a decision.
    moderation text NOT NULL CHECK (moderation IN ('shown', 'held', 'hidden')),
    opened_at timestamptz NOT NULL DEFAULT now(),
    stock_published_at timestamptz,
    CHECK (num_nonnulls(latitude, longitude) IN (0, 2))
);
SELECT kernel.owned_by_space('stores', 'store_id');
SELECT kernel.moderated('stores');

-- The accounts besides its owner that run a store.
CREATE TABLE staff (
    store_id uuid NOT NULL REFERENCES stores ON DELETE CASCADE,
    user_id uuid NOT NULL,
    added_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (store_id, user_id)
);
CREATE INDEX ON staff (user_id);
SELECT kernel.owned_by_space('staff', 'store_id');
CREATE POLICY member ON staff FOR SELECT TO riffle_store USING (user_id = kernel.acting_user());
CREATE POLICY leaving ON staff FOR DELETE TO riffle_store USING (user_id = kernel.acting_user());
CREATE POLICY erasure_of_member ON staff TO riffle_erasure USING (user_id = kernel.acting_user());

-- Whether the acting user is on a store's staff.
CREATE FUNCTION staffed(store uuid) RETURNS boolean
LANGUAGE sql STABLE
AS $$ SELECT EXISTS (SELECT FROM store.staff m WHERE m.store_id = store AND m.user_id = kernel.acting_user()) $$;

-- Staff run a store's page; only its owner opens or closes it.
CREATE POLICY staffed ON stores FOR SELECT TO riffle_store USING (staffed(store_id));
CREATE POLICY staffed_edit ON stores FOR UPDATE TO riffle_store
    USING (staffed(store_id)) WITH CHECK (staffed(store_id));
CREATE POLICY shown ON stores FOR SELECT TO riffle_store USING (moderation = 'shown');

-- What a store has for sale: copies of a product in one finish, language, and condition, and
-- the price of one, in the store's currency.
CREATE TABLE stock (
    store_id uuid NOT NULL REFERENCES stores ON DELETE CASCADE,
    game_id text NOT NULL CHECK (char_length(game_id) BETWEEN 1 AND 100),
    product_id text NOT NULL CHECK (char_length(product_id) BETWEEN 1 AND 100),
    finish text NOT NULL CHECK (char_length(finish) BETWEEN 1 AND 100),
    lang text NOT NULL CHECK (char_length(lang) BETWEEN 1 AND 100),
    condition text NOT NULL CHECK (char_length(condition) BETWEEN 1 AND 100),
    quantity integer NOT NULL CHECK (quantity > 0),
    price numeric(18, 6) NOT NULL CHECK (price > 0),
    PRIMARY KEY (store_id, game_id, product_id, finish, lang, condition)
);
CREATE INDEX ON stock (game_id, product_id);

-- What a store buys: a product in one finish, at a share of the buylist vendor's sell price,
-- and how many copies it still takes, if it says.
CREATE TABLE buylist (
    store_id uuid NOT NULL REFERENCES stores ON DELETE CASCADE,
    game_id text NOT NULL CHECK (char_length(game_id) BETWEEN 1 AND 100),
    product_id text NOT NULL CHECK (char_length(product_id) BETWEEN 1 AND 100),
    finish text NOT NULL CHECK (char_length(finish) BETWEEN 1 AND 100),
    percent integer NOT NULL CHECK (percent BETWEEN 1 AND 100),
    wanted integer CHECK (wanted > 0),
    PRIMARY KEY (store_id, game_id, product_id, finish)
);

SELECT kernel.owned_by_space(tbl, 'store_id') FROM unnest(ARRAY['stock', 'buylist']::regclass[]) AS tbl;
CREATE POLICY staffed ON stock TO riffle_store USING (staffed(store_id)) WITH CHECK (staffed(store_id));
CREATE POLICY staffed ON buylist TO riffle_store USING (staffed(store_id)) WITH CHECK (staffed(store_id));
CREATE POLICY shown ON stock FOR SELECT TO riffle_store
    USING (EXISTS (SELECT FROM stores s WHERE s.store_id = stock.store_id AND s.moderation = 'shown'));
CREATE POLICY shown ON buylist FOR SELECT TO riffle_store
    USING (EXISTS (SELECT FROM stores s WHERE s.store_id = buylist.store_id AND s.moderation = 'shown'));
