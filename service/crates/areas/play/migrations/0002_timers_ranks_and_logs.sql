-- A draft keeps going when a person stops picking: once a pick has waited longer than the
-- draft's timer, a bot takes the seat of whoever has not made it. And a player's rank
-- readings and game logs, synced from their devices, and the feed of results people chose to
-- share with Riffle's database.

SELECT kernel.install_changes();
SELECT kernel.install_consented();

ALTER TABLE play_tables ADD COLUMN started_at timestamptz;

-- How long one pick may wait before a bot takes the seat. A day suits a draft over days.
ALTER TABLE drafts ADD COLUMN pick_seconds integer NOT NULL DEFAULT 86400 CHECK (pick_seconds > 0);

-- When a bot took a person's seat. Their picks so far stay theirs; the bot makes the rest.
ALTER TABLE players ADD COLUMN dropped_at timestamptz;

CREATE POLICY asked ON drafts FOR SELECT TO riffle_play_migrate USING (true);
CREATE POLICY asked ON picks FOR SELECT TO riffle_play_migrate USING (true);
CREATE POLICY dropped ON players FOR UPDATE TO riffle_play_migrate USING (true);
CREATE POLICY finished ON play_tables FOR UPDATE TO riffle_play_migrate USING (true);

-- Give a bot the seat of every person who has kept the draft at a table waiting longer than
-- its timer. The draft waits on the pick no person has made yet; the seats waiting are those
-- with the fewest picks, and the wait began with the last pick made, the last seat a bot
-- took, or the start, so whoever is left has a whole timer after a seat is taken. Anyone at
-- the table may set it off, and it answers only for a draft still being picked.
CREATE FUNCTION drop_late(asked uuid) RETURNS void
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path = play, pg_temp
AS $$
    WITH counted AS (
        SELECT p.seat, (SELECT count(*) FROM picks k WHERE k.table_id = asked AND k.seat = p.seat) AS made
        FROM players p WHERE p.table_id = asked AND p.user_id IS NOT NULL AND p.dropped_at IS NULL
    ),
    late AS (
        SELECT FROM drafts d JOIN play_tables t USING (table_id)
        WHERE d.table_id = asked AND t.state = 'playing' AND at_table(asked)
          AND (SELECT min(made) FROM counted) < d.packs * d.pack_size
          AND greatest(t.started_at, (SELECT max(picked_at) FROM picks WHERE table_id = asked),
                       (SELECT max(dropped_at) FROM players WHERE table_id = asked))
              + make_interval(secs => d.pick_seconds) < now()
    )
    UPDATE players SET dropped_at = now()
    WHERE table_id = asked AND EXISTS (SELECT FROM late)
      AND seat IN (SELECT seat FROM counted WHERE made = (SELECT min(made) FROM counted))
$$;

-- Mark a draft whose last pick was made as done, for whoever made it.
CREATE FUNCTION finish(asked uuid) RETURNS void
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path = play, pg_temp
AS $$ UPDATE play_tables SET state = 'done' WHERE table_id = asked AND state = 'playing' AND at_table(asked) $$;

REVOKE ALL ON FUNCTION drop_late(uuid), finish(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION drop_late(uuid), finish(uuid) TO riffle_play;

-- A reading of a player's rank or rating on one ladder, in the game's own measure, as the
-- companion read it from the client or the player recorded it.
CREATE TABLE rank_readings (
    space_id uuid NOT NULL,
    row_id text NOT NULL,
    version integer NOT NULL,
    number bigint NOT NULL,
    updated_at timestamptz NOT NULL,
    key_id text,
    ciphertext text,
    market text,
    ladder text,
    rank text,
    rating numeric(12, 3),
    as_of timestamptz,
    source text CHECK (source IN ('companion', 'import', 'hand')),
    PRIMARY KEY (space_id, row_id),
    CHECK (key_id IS NOT NULL OR rank IS NOT NULL OR rating IS NOT NULL)
);
SELECT kernel.synced('rank_readings', ARRAY['market', 'ladder', 'as_of', 'source']);

-- A game client's log of the player's own games, kept as an asset, with the parser that read
-- it, so a replay of it can be shown.
CREATE TABLE game_logs (
    space_id uuid NOT NULL,
    row_id text NOT NULL,
    version integer NOT NULL,
    number bigint NOT NULL,
    updated_at timestamptz NOT NULL,
    key_id text,
    ciphertext text,
    client text,
    client_version text,
    asset_id text,
    parser_version text,
    match_id text,
    PRIMARY KEY (space_id, row_id)
);
SELECT kernel.synced('game_logs', ARRAY['client', 'client_version', 'asset_id', 'parser_version']);
