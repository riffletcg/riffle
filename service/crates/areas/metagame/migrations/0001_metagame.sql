-- The metagame: a read-only copy of the metagame dataset of the releases (events, the lists
-- played at them, and each list's lines), loaded the way the catalog is. A player is known
-- by the release's pseudonym and never by a name.

SELECT kernel.install_rate_counters();
SELECT kernel.install_releases();

CREATE TABLE events (
    release text NOT NULL,
    game_id text NOT NULL,
    event_id text NOT NULL,
    source text NOT NULL,
    name text NOT NULL,
    format text NOT NULL,
    kind text NOT NULL,
    date date NOT NULL,
    players integer,
    url text NOT NULL,
    PRIMARY KEY (release, event_id)
) PARTITION BY LIST (release);
CREATE INDEX ON events (release, game_id, date DESC, event_id);

CREATE TABLE lists (
    release text NOT NULL,
    game_id text NOT NULL,
    list_id text NOT NULL,
    event_id text NOT NULL,
    kind text NOT NULL,
    player_id text,
    rank integer,
    wins integer,
    losses integer,
    draws integer,
    PRIMARY KEY (release, list_id)
) PARTITION BY LIST (release);
CREATE INDEX ON lists (release, event_id);
CREATE INDEX ON lists (release, player_id);

CREATE TABLE entries (
    release text NOT NULL,
    game_id text NOT NULL,
    list_id text NOT NULL,
    section text NOT NULL,
    line integer NOT NULL,
    name text NOT NULL,
    qty integer NOT NULL,
    item_id text,
    product_id text,
    PRIMARY KEY (release, list_id, section, line)
) PARTITION BY LIST (release);

SELECT kernel.release_table('metagame', tbl)
FROM unnest(ARRAY['events', 'lists', 'entries']::regclass[]) AS tbl;
