-- The catalog: a read-only copy of two datasets of the releases, the catalog and the search
-- tables. Nothing here belongs to a person, so every row is shown to everyone; what row-level
-- security guards is writing. Only the release load writes, and only by adding a whole
-- release as partitions of its own and then moving one pointer, so a reader sees all of the
-- old release or all of the new one. The columns are the published tables' own, as far as
-- the service reads them.

SELECT kernel.install_rate_counters();
SELECT kernel.install_releases();

CREATE TABLE games (
    release text NOT NULL,
    game_id text NOT NULL,
    name text NOT NULL,
    components text[] NOT NULL DEFAULT '{}',
    markets text[] NOT NULL DEFAULT '{}',
    finishes text[] NOT NULL DEFAULT '{}',
    PRIMARY KEY (release, game_id)
) PARTITION BY LIST (release);

CREATE TABLE sets (
    release text NOT NULL,
    game_id text NOT NULL,
    set_id text NOT NULL,
    code text NOT NULL,
    name text NOT NULL,
    set_type text,
    released_at date,
    PRIMARY KEY (release, game_id, set_id)
) PARTITION BY LIST (release);

CREATE TABLE items (
    release text NOT NULL,
    game_id text NOT NULL,
    item_id text NOT NULL,
    component text NOT NULL,
    name text NOT NULL,
    collectible boolean NOT NULL DEFAULT true,
    merged_into text,
    PRIMARY KEY (release, game_id, item_id)
) PARTITION BY LIST (release);

-- What can be bought or held: a printing, or a sealed product. A printing's set is its
-- product's.
CREATE TABLE products (
    release text NOT NULL,
    game_id text NOT NULL,
    product_id text NOT NULL,
    product_type text NOT NULL,
    set_id text,
    name text NOT NULL,
    PRIMARY KEY (release, game_id, product_id)
) PARTITION BY LIST (release);
CREATE INDEX ON products (release, game_id, set_id);

CREATE TABLE printings (
    release text NOT NULL,
    game_id text NOT NULL,
    product_id text NOT NULL,
    item_id text NOT NULL,
    collector_number text NOT NULL,
    lang text NOT NULL,
    rarity text,
    finishes text[] NOT NULL DEFAULT '{}',
    illustration_id text,
    image_url text,
    PRIMARY KEY (release, game_id, product_id)
) PARTITION BY LIST (release);
CREATE INDEX ON printings (release, game_id, item_id);

CREATE TABLE rulings (
    release text NOT NULL,
    game_id text NOT NULL,
    item_id text NOT NULL,
    published_at date NOT NULL,
    source text NOT NULL,
    text_sha256 text NOT NULL,
    text text NOT NULL,
    PRIMARY KEY (release, game_id, item_id, published_at, source, text_sha256)
) PARTITION BY LIST (release);

CREATE TABLE legalities (
    release text NOT NULL,
    game_id text NOT NULL,
    format text NOT NULL,
    item_id text NOT NULL,
    market text NOT NULL,
    status text NOT NULL,
    PRIMARY KEY (release, game_id, format, item_id, market)
) PARTITION BY LIST (release);
CREATE INDEX ON legalities (release, game_id, item_id);

-- The search dataset: one row per item and one per printing, each with every field the
-- search language asks about kept whole in `fields`, and every name an item goes by.
CREATE TABLE search_items (
    release text NOT NULL,
    game_id text NOT NULL,
    item_id text NOT NULL,
    name text NOT NULL,
    fields jsonb NOT NULL,
    PRIMARY KEY (release, game_id, item_id)
) PARTITION BY LIST (release);

CREATE TABLE search_printings (
    release text NOT NULL,
    game_id text NOT NULL,
    product_id text NOT NULL,
    item_id text NOT NULL,
    fields jsonb NOT NULL,
    PRIMARY KEY (release, game_id, product_id)
) PARTITION BY LIST (release);

CREATE TABLE search_names (
    release text NOT NULL,
    game_id text NOT NULL,
    item_id text NOT NULL,
    lang text NOT NULL,
    name text NOT NULL,
    folded text NOT NULL,
    "from" text NOT NULL,
    PRIMARY KEY (release, game_id, item_id, lang, name)
) PARTITION BY LIST (release);
CREATE INDEX ON search_names (release, game_id, folded);

SELECT kernel.release_table('catalog', tbl)
FROM unnest(ARRAY['games', 'sets', 'items', 'products', 'printings', 'rulings', 'legalities']::regclass[]) AS tbl;
SELECT kernel.release_table('search', tbl)
FROM unnest(ARRAY['search_items', 'search_printings', 'search_names']::regclass[]) AS tbl;
