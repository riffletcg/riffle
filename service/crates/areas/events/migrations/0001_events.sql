-- Events an organiser runs for a group: who registers and the list each submits, the rounds
-- and their pairings, each table's result, and the judge calls made from a table. Public
-- events wait until they are decided on, so an event is seen only by its group's members.

SELECT kernel.install_rate_counters();

CREATE TABLE events (
    event_id uuid PRIMARY KEY,
    organiser_id uuid NOT NULL,
    group_id uuid NOT NULL,
    game_id text NOT NULL,
    format text NOT NULL,
    kind text NOT NULL CHECK (kind IN ('tournament', 'league', 'cube_night', 'pod')),
    name text NOT NULL,
    starts_at timestamptz NOT NULL,
    state text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'running', 'done')),
    -- What moderation says of the name: shown, held for the check, or hidden by a decision.
    moderation text NOT NULL CHECK (moderation IN ('shown', 'held', 'hidden')),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX ON events (group_id, starts_at);
SELECT kernel.owned_by_user('events', 'organiser_id');
CREATE POLICY grouped ON events FOR SELECT TO riffle_events
    USING (group_id = ANY (kernel.acting_groups()) AND moderation = 'shown');
SELECT kernel.moderated('events');
CREATE POLICY asked ON events FOR SELECT TO riffle_events_migrate USING (true);

CREATE TABLE registrations (
    event_id uuid NOT NULL REFERENCES events ON DELETE CASCADE,
    user_id uuid NOT NULL,
    registered_at timestamptz NOT NULL DEFAULT now(),
    -- The list submitted, kept as it stood when it was submitted, for a judge to check.
    list_space uuid,
    list_id text,
    list_version text,
    list_text text,
    submitted_at timestamptz,
    -- Once the event starts, a submitted list can no longer change.
    locked_at timestamptz,
    PRIMARY KEY (event_id, user_id)
);
CREATE INDEX ON registrations (user_id);
CREATE POLICY asked ON registrations FOR SELECT TO riffle_events_migrate USING (true);

-- Whether the acting user organises an event, and whether they play in it. A policy on these
-- tables cannot ask them itself, so these ask as their owner and answer only yes or no.
CREATE FUNCTION organiser_of(asked uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = events, pg_temp
AS $$ SELECT EXISTS (SELECT FROM events WHERE event_id = asked AND organiser_id = kernel.acting_user()) $$;
CREATE FUNCTION playing_in(asked uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = events, pg_temp
AS $$ SELECT EXISTS (SELECT FROM registrations WHERE event_id = asked AND user_id = kernel.acting_user()) $$;
-- How many have registered for an event, which anyone who sees it may know.
CREATE FUNCTION registered(asked uuid) RETURNS bigint
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = events, pg_temp
AS $$ SELECT count(*) FROM registrations WHERE event_id = asked $$;
REVOKE ALL ON FUNCTION organiser_of(uuid), playing_in(uuid), registered(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION organiser_of(uuid), playing_in(uuid) TO riffle_events, riffle_erasure;
GRANT EXECUTE ON FUNCTION registered(uuid) TO riffle_events;

SELECT kernel.owned_by_user('registrations');
CREATE POLICY organised ON registrations TO riffle_events
    USING (organiser_of(event_id)) WITH CHECK (organiser_of(event_id));
CREATE POLICY erasure_of_event ON registrations TO riffle_erasure USING (organiser_of(event_id));

-- A round's tables: two players, or one with a bye. A player who was erased is no one.
CREATE TABLE pairings (
    event_id uuid NOT NULL REFERENCES events ON DELETE CASCADE,
    round integer NOT NULL CHECK (round > 0),
    table_no integer NOT NULL CHECK (table_no > 0),
    first_id uuid,
    second_id uuid,
    -- Games won by each player, and drawn, once someone at the table or the organiser says.
    first_wins integer CHECK (first_wins >= 0),
    second_wins integer CHECK (second_wins >= 0),
    draws integer CHECK (draws >= 0),
    reported_by uuid,
    PRIMARY KEY (event_id, round, table_no)
);
SELECT kernel.protect('pairings');
GRANT SELECT, INSERT, UPDATE ON pairings TO riffle_events;
CREATE POLICY seen ON pairings FOR SELECT TO riffle_events
    USING (organiser_of(event_id) OR playing_in(event_id));
CREATE POLICY paired ON pairings FOR INSERT TO riffle_events WITH CHECK (organiser_of(event_id));
CREATE POLICY reported ON pairings FOR UPDATE TO riffle_events
    USING (organiser_of(event_id) OR kernel.acting_user() IN (first_id, second_id))
    WITH CHECK (reported_by = kernel.acting_user());
GRANT SELECT, UPDATE, DELETE ON pairings TO riffle_erasure;
CREATE POLICY erasure ON pairings TO riffle_erasure
    USING (organiser_of(event_id) OR kernel.acting_user() IN (first_id, second_id, reported_by));

-- A judge called to a table.
CREATE TABLE judge_calls (
    call_id uuid PRIMARY KEY,
    event_id uuid NOT NULL REFERENCES events ON DELETE CASCADE,
    caller_id uuid NOT NULL,
    round integer NOT NULL,
    table_no integer NOT NULL,
    called_at timestamptz NOT NULL DEFAULT now(),
    resolved_at timestamptz,
    resolution text
);
SELECT kernel.owned_by_user('judge_calls', 'caller_id');
CREATE POLICY organised ON judge_calls TO riffle_events
    USING (organiser_of(event_id)) WITH CHECK (organiser_of(event_id));
CREATE POLICY erasure_of_event ON judge_calls TO riffle_erasure USING (organiser_of(event_id));
