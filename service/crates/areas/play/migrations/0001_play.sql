-- Play: tables people sit at, the invitations to them, a draft dealt at a table, and the
-- result each player records.
--
-- Whoever is at a table (its host, a player, or someone invited) sees the table and
-- everything at it; nobody else does. A draft is kept as its seed and the picks made, and
-- dealt again from them whenever it is read, so the engine's rules decide every pack.

SELECT kernel.install_rate_counters();

CREATE TABLE play_tables (
    table_id uuid PRIMARY KEY,
    host_id uuid NOT NULL,
    game_id text NOT NULL,
    kind text NOT NULL CHECK (kind IN ('match', 'draft')),
    seats integer NOT NULL CHECK (seats BETWEEN 2 AND 8),
    state text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'playing', 'done')),
    created_at timestamptz NOT NULL DEFAULT now()
);

-- A seat taken by a person, or by a bot where `user_id` is empty.
CREATE TABLE players (
    table_id uuid NOT NULL REFERENCES play_tables ON DELETE CASCADE,
    seat integer NOT NULL,
    user_id uuid,
    joined_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (table_id, seat),
    UNIQUE (table_id, user_id)
);
CREATE INDEX ON players (user_id);

CREATE TABLE invitations (
    table_id uuid NOT NULL REFERENCES play_tables ON DELETE CASCADE,
    invitee_id uuid NOT NULL,
    invited_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (table_id, invitee_id)
);
CREATE INDEX ON invitations (invitee_id);

CREATE TABLE results (
    table_id uuid NOT NULL REFERENCES play_tables ON DELETE CASCADE,
    user_id uuid NOT NULL,
    result text NOT NULL CHECK (result IN ('win', 'loss', 'draw')),
    games_won integer NOT NULL CHECK (games_won >= 0),
    games_lost integer NOT NULL CHECK (games_lost >= 0),
    reported_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (table_id, user_id)
);

-- What a draft is dealt from: the cube's items, the packs each seat opens, and the seed.
CREATE TABLE drafts (
    table_id uuid PRIMARY KEY REFERENCES play_tables ON DELETE CASCADE,
    seed bigint NOT NULL,
    packs integer NOT NULL CHECK (packs > 0),
    pack_size integer NOT NULL CHECK (pack_size > 0),
    cube text[] NOT NULL
);

-- A pick a person made, by the place of its item in the cube. A bot's picks are not kept:
-- they follow from the seed.
CREATE TABLE picks (
    table_id uuid NOT NULL REFERENCES drafts ON DELETE CASCADE,
    seat integer NOT NULL,
    round integer NOT NULL,
    pick integer NOT NULL,
    item integer NOT NULL,
    picked_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (table_id, seat, round, pick)
);

-- Whether the acting user is at a table, and whether they host it. A policy on these
-- tables cannot ask them itself, so these ask as their owner and answer only yes or no.
CREATE FUNCTION at_table(asked uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = play, pg_temp
AS $$
    SELECT EXISTS (SELECT FROM play_tables WHERE table_id = asked AND host_id = kernel.acting_user())
        OR EXISTS (SELECT FROM players WHERE table_id = asked AND user_id = kernel.acting_user())
        OR EXISTS (SELECT FROM invitations WHERE table_id = asked AND invitee_id = kernel.acting_user())
$$;
CREATE FUNCTION host_of(asked uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = play, pg_temp
AS $$ SELECT EXISTS (SELECT FROM play_tables WHERE table_id = asked AND host_id = kernel.acting_user()) $$;
CREATE FUNCTION seat_of(asked uuid) RETURNS integer
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = play, pg_temp
AS $$ SELECT seat FROM players WHERE table_id = asked AND user_id = kernel.acting_user() $$;

SELECT kernel.protect('play_tables');
GRANT SELECT, INSERT, UPDATE, DELETE ON play_tables TO riffle_play;
CREATE POLICY owned ON play_tables TO riffle_play
    USING (host_id = kernel.acting_user()) WITH CHECK (host_id = kernel.acting_user());
CREATE POLICY joined ON play_tables FOR SELECT TO riffle_play USING (at_table(table_id));
CREATE POLICY asked ON play_tables FOR SELECT TO riffle_play_migrate USING (true);
SELECT kernel.erasable('play_tables', 'host_id = kernel.acting_user()');

SELECT kernel.protect('players');
GRANT SELECT, INSERT, UPDATE, DELETE ON players TO riffle_play;
CREATE POLICY together ON players FOR SELECT TO riffle_play USING (at_table(table_id));
CREATE POLICY run_by_host ON players TO riffle_play USING (host_of(table_id)) WITH CHECK (host_of(table_id));
CREATE POLICY sits ON players FOR INSERT TO riffle_play
    WITH CHECK (user_id = kernel.acting_user() AND at_table(table_id));
CREATE POLICY asked ON players FOR SELECT TO riffle_play_migrate USING (true);
SELECT kernel.erasable('players', 'user_id = kernel.acting_user() OR host_of(table_id)');

SELECT kernel.protect('invitations');
GRANT SELECT, INSERT, DELETE ON invitations TO riffle_play;
CREATE POLICY together ON invitations FOR SELECT TO riffle_play USING (at_table(table_id));
CREATE POLICY run_by_host ON invitations TO riffle_play USING (host_of(table_id)) WITH CHECK (host_of(table_id));
CREATE POLICY declines ON invitations FOR DELETE TO riffle_play USING (invitee_id = kernel.acting_user());
CREATE POLICY asked ON invitations FOR SELECT TO riffle_play_migrate USING (true);
SELECT kernel.erasable('invitations', 'invitee_id = kernel.acting_user() OR host_of(table_id)');

SELECT kernel.protect('results');
GRANT SELECT, INSERT, UPDATE, DELETE ON results TO riffle_play;
CREATE POLICY together ON results FOR SELECT TO riffle_play USING (at_table(table_id));
CREATE POLICY owned ON results TO riffle_play
    USING (user_id = kernel.acting_user()) WITH CHECK (user_id = kernel.acting_user() AND seat_of(table_id) IS NOT NULL);
SELECT kernel.erasable('results', 'user_id = kernel.acting_user() OR host_of(table_id)');

SELECT kernel.protect('drafts');
GRANT SELECT, INSERT ON drafts TO riffle_play;
CREATE POLICY together ON drafts FOR SELECT TO riffle_play USING (at_table(table_id));
CREATE POLICY run_by_host ON drafts FOR INSERT TO riffle_play WITH CHECK (host_of(table_id));
SELECT kernel.erasable('drafts', 'host_of(table_id)');

SELECT kernel.protect('picks');
GRANT SELECT, INSERT ON picks TO riffle_play;
CREATE POLICY together ON picks FOR SELECT TO riffle_play USING (at_table(table_id));
CREATE POLICY own_seat ON picks FOR INSERT TO riffle_play WITH CHECK (seat = seat_of(table_id));
SELECT kernel.erasable('picks', 'host_of(table_id)');

REVOKE ALL ON FUNCTION at_table(uuid), host_of(uuid), seat_of(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION at_table(uuid), host_of(uuid), seat_of(uuid) TO riffle_play, riffle_erasure;
