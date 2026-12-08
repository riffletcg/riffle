-- An event's judges read its tables, their results, and the standings that follow, as its
-- organiser and players do, and hear of their changes. They write nothing but the rulings on
-- judge calls.
CREATE POLICY judged ON pairings FOR SELECT TO riffle_events USING (judge_of(event_id));
DROP POLICY followed ON changes;
CREATE POLICY followed ON changes FOR SELECT TO riffle_events USING (
    CASE kind
        WHEN 'pairing' THEN organiser_of(event_id) OR playing_in(event_id) OR judge_of(event_id)
        WHEN 'result' THEN organiser_of(event_id) OR playing_in(event_id) OR judge_of(event_id)
        WHEN 'judge_call' THEN organiser_of(event_id) OR judge_of(event_id)
        ELSE EXISTS (SELECT FROM events WHERE events.event_id = changes.event_id)
    END
);

-- A registration is a member's own; or one the organiser entered for a player with no
-- account, with the name the organiser gave and the list the player handed in, as part of
-- the organiser's record of the event; or, once a player of an event that started erased
-- their account, a deleted player's, which keeps its place in the standings under an id of
-- the event's own and nothing of what they submitted. An entered player whose entry
-- moderation removed keeps their place with an empty name.
ALTER TABLE registrations
    ADD COLUMN player_name text,
    ADD COLUMN deleted boolean NOT NULL DEFAULT false,
    ADD CONSTRAINT entered_or_deleted CHECK (NOT (deleted AND player_name IS NOT NULL));

-- The players of an event who are not members by their own account: those the organiser
-- entered, named once moderation shows their entry, and the deleted. Whoever reads the
-- standings reads these, and no one else learns of them.
CREATE FUNCTION named_players(asked uuid)
RETURNS TABLE (user_id uuid, player_name text, deleted boolean)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = events, pg_temp
AS $$
    SELECT user_id, CASE WHEN list_moderation = 'shown' THEN player_name END, deleted
    FROM registrations
    WHERE event_id = asked AND (player_name IS NOT NULL OR deleted)
      AND (organiser_of(asked) OR playing_in(asked) OR judge_of(asked))
$$;
REVOKE ALL ON FUNCTION named_players(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION named_players(uuid) TO riffle_events;
ALTER FUNCTION named_players(uuid) OWNER TO riffle_events_definer;

-- Erasure turns a player of a started event into a deleted player: the registration keeps
-- the event's own id for them and nothing else, and the tables name that id instead.
-- Postgres holds a changed row to the role's reading policies too, so the erasure role reads
-- what it wrote.
CREATE POLICY erasure_deleted ON registrations FOR UPDATE TO riffle_erasure
    USING (user_id = kernel.acting_user()) WITH CHECK (deleted);
CREATE POLICY erasure_deleted_read ON registrations FOR SELECT TO riffle_erasure USING (deleted);
CREATE POLICY erasure_stand_in ON pairings FOR UPDATE TO riffle_erasure
    USING (kernel.acting_user() IN (first_id, second_id, reported_by))
    WITH CHECK (
        kernel.acting_user() IS DISTINCT FROM first_id
        AND kernel.acting_user() IS DISTINCT FROM second_id
        AND kernel.acting_user() IS DISTINCT FROM reported_by
    );
CREATE POLICY erasure_stand_in_read ON pairings FOR SELECT TO riffle_erasure USING (
    EXISTS (SELECT FROM registrations r WHERE r.event_id = pairings.event_id AND r.deleted
            AND r.user_id IN (pairings.first_id, pairings.second_id))
);
