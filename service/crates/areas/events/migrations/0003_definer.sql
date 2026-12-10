-- The functions the policies ask run as the area's definer role. It reads only the tables
-- those functions need and serves nothing else, so the migration role no longer acts while a
-- request is served (ADR 0044).

GRANT SELECT ON events, registrations, judges TO riffle_events_definer;
CREATE POLICY defined ON events FOR SELECT TO riffle_events_definer USING (true);
CREATE POLICY defined ON registrations FOR SELECT TO riffle_events_definer USING (true);
CREATE POLICY defined ON judges FOR SELECT TO riffle_events_definer USING (true);

ALTER FUNCTION organiser_of(uuid) OWNER TO riffle_events_definer;
ALTER FUNCTION playing_in(uuid) OWNER TO riffle_events_definer;
ALTER FUNCTION registered(uuid) OWNER TO riffle_events_definer;
ALTER FUNCTION judge_of(uuid) OWNER TO riffle_events_definer;
ALTER FUNCTION judges_told(uuid) OWNER TO riffle_events_definer;

DROP POLICY asked ON events;
DROP POLICY asked ON registrations;
