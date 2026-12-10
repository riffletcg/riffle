-- The functions the policies ask run as the area's definer role. It reads only the tables
-- those functions need and serves nothing else, so the migration role no longer acts while a
-- request is served (ADR 0044).

GRANT SELECT ON playgroups, group_members TO riffle_social_definer;
CREATE POLICY defined ON playgroups FOR SELECT TO riffle_social_definer USING (true);
CREATE POLICY defined ON group_members FOR SELECT TO riffle_social_definer USING (true);

ALTER FUNCTION member_of(uuid) OWNER TO riffle_social_definer;
ALTER FUNCTION owner_of(uuid) OWNER TO riffle_social_definer;

DROP POLICY asked ON playgroups;
DROP POLICY asked ON group_members;
