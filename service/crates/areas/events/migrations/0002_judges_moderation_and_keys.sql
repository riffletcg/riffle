-- What the area tells others commits with the write that caused it, through its outbox, and
-- each write a client may send again keeps its first result under the client's key (ADR 0044).
-- Every text one person writes for another to read passes moderation: an event's name, the
-- list a player submits, and the ruling on a judge call. And the organiser appoints judges for
-- an event, who read and resolve its judge calls and those of no other event.

SELECT kernel.install_outbox();
SELECT kernel.install_idempotency();

-- A list is checked each time it is submitted, under an id of its own, so a decision reaches
-- the submission it was about and no later one. One held or hidden is read by its player alone.
ALTER TABLE registrations
    ADD COLUMN list_shown_id uuid UNIQUE,
    ADD COLUMN list_moderation text CHECK (list_moderation IN ('shown', 'held', 'hidden'));
SELECT kernel.moderated('registrations');

CREATE TABLE judges (
    event_id uuid NOT NULL REFERENCES events ON DELETE CASCADE,
    user_id uuid NOT NULL,
    appointed_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (event_id, user_id)
);
CREATE INDEX ON judges (user_id);

-- Whether the acting user judges an event, asked as the area's definer, as the others are.
CREATE FUNCTION judge_of(asked uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = events, pg_temp
AS $$ SELECT EXISTS (SELECT FROM judges WHERE event_id = asked AND user_id = kernel.acting_user()) $$;
-- The judges of an event, to tell them of a call: a player at the event may ask, and no one
-- else learns who judges.
CREATE FUNCTION judges_told(asked uuid) RETURNS SETOF uuid
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = events, pg_temp
AS $$ SELECT user_id FROM judges WHERE event_id = asked AND playing_in(asked) ORDER BY user_id $$;
REVOKE ALL ON FUNCTION judge_of(uuid), judges_told(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION judge_of(uuid) TO riffle_events, riffle_erasure;
GRANT EXECUTE ON FUNCTION judges_told(uuid) TO riffle_events;

-- The organiser appoints and removes judges; a judge sees who judges with them.
SELECT kernel.protect('judges');
GRANT SELECT, INSERT, DELETE ON judges TO riffle_events;
CREATE POLICY appointed ON judges TO riffle_events
    USING (organiser_of(event_id)) WITH CHECK (organiser_of(event_id));
CREATE POLICY judging ON judges FOR SELECT TO riffle_events USING (judge_of(event_id));
SELECT kernel.erasable('judges', 'user_id = kernel.acting_user() OR organiser_of(event_id)');

-- Who resolved a call, and what moderation says of the ruling: one held or hidden is read by
-- the judge who wrote it alone.
ALTER TABLE judge_calls
    ADD COLUMN resolved_by uuid,
    ADD COLUMN resolution_moderation text CHECK (resolution_moderation IN ('shown', 'held', 'hidden'));
CREATE POLICY judged ON judge_calls FOR SELECT TO riffle_events USING (judge_of(event_id));
CREATE POLICY ruled ON judge_calls FOR UPDATE TO riffle_events
    USING (judge_of(event_id)) WITH CHECK (judge_of(event_id));
CREATE POLICY erasure_of_ruling ON judge_calls TO riffle_erasure USING (resolved_by = kernel.acting_user());
SELECT kernel.moderated('judge_calls');
