-- What changes at an event, numbered in order, for the event's page to follow live. A change
-- names only what to read again, and never who made it, so it holds nothing of a person's.
-- A page that lost its stream asks for the changes after the last number it heard.

CREATE TABLE changes (
    number bigint PRIMARY KEY,
    event_id uuid NOT NULL REFERENCES events ON DELETE CASCADE,
    kind text NOT NULL CHECK (kind IN ('event', 'registration', 'pairing', 'result', 'judge_call')),
    round integer,
    table_no integer
);
CREATE INDEX ON changes (event_id, number);
-- A change's number is taken before it is written: the writer of a change may not be one who
-- reads it, such as a player calling a judge, so the insert cannot return it.
CREATE SEQUENCE change_numbers OWNED BY changes.number;
GRANT USAGE ON SEQUENCE change_numbers TO riffle_events;
SELECT kernel.protect('changes');
GRANT SELECT, INSERT ON changes TO riffle_events;
-- Each change is seen by those who may read what changed: the event and its registrations by
-- whoever sees the event, the tables by the organiser and the players, and the judge calls by
-- the organiser and the judges.
CREATE POLICY followed ON changes FOR SELECT TO riffle_events USING (
    CASE kind
        WHEN 'pairing' THEN organiser_of(event_id) OR playing_in(event_id)
        WHEN 'result' THEN organiser_of(event_id) OR playing_in(event_id)
        WHEN 'judge_call' THEN organiser_of(event_id) OR judge_of(event_id)
        ELSE EXISTS (SELECT FROM events WHERE events.event_id = changes.event_id)
    END
);
CREATE POLICY made ON changes FOR INSERT TO riffle_events
    WITH CHECK (EXISTS (SELECT FROM events WHERE events.event_id = changes.event_id));

-- An event's judges read its registrations, and the lists submitted, as its organiser does.
CREATE POLICY judged ON registrations FOR SELECT TO riffle_events USING (judge_of(event_id));
