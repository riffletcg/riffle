-- Whether a shared row may be shown is asked as the area's definer role, which reads only
-- moderation's verdicts and serves nothing else, so the migration role no longer acts while
-- a request is served (ADR 0044).

GRANT SELECT ON moderated TO riffle_lists_definer;
CREATE POLICY defined ON moderated FOR SELECT TO riffle_lists_definer USING (true);
ALTER FUNCTION shown(uuid, text, text) OWNER TO riffle_lists_definer;
DROP POLICY asked ON moderated;
