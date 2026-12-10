-- The functions the policies ask, and the two that move a draft along, run as the area's
-- definer role. It reads and changes only what those functions need and serves nothing
-- else, so the migration role no longer acts while a request is served (ADR 0044).

GRANT SELECT ON play_tables, players, invitations, drafts, picks TO riffle_play_definer;
GRANT UPDATE ON play_tables, players TO riffle_play_definer;
CREATE POLICY defined ON play_tables FOR SELECT TO riffle_play_definer USING (true);
CREATE POLICY defined ON players FOR SELECT TO riffle_play_definer USING (true);
CREATE POLICY defined ON invitations FOR SELECT TO riffle_play_definer USING (true);
CREATE POLICY defined ON drafts FOR SELECT TO riffle_play_definer USING (true);
CREATE POLICY defined ON picks FOR SELECT TO riffle_play_definer USING (true);
CREATE POLICY dropped_by_definer ON players FOR UPDATE TO riffle_play_definer USING (true);
CREATE POLICY finished_by_definer ON play_tables FOR UPDATE TO riffle_play_definer USING (true);

ALTER FUNCTION at_table(uuid) OWNER TO riffle_play_definer;
ALTER FUNCTION host_of(uuid) OWNER TO riffle_play_definer;
ALTER FUNCTION seat_of(uuid) OWNER TO riffle_play_definer;
ALTER FUNCTION drop_late(uuid) OWNER TO riffle_play_definer;
ALTER FUNCTION finish(uuid) OWNER TO riffle_play_definer;

DROP POLICY asked ON play_tables;
DROP POLICY asked ON players;
DROP POLICY asked ON invitations;
DROP POLICY asked ON drafts;
DROP POLICY asked ON picks;
DROP POLICY dropped ON players;
DROP POLICY finished ON play_tables;
