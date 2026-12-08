-- The id moderation knows a shared row by, so that a reader can report it. It is given only
-- for a row shown to others, and read as the area's definer, as `shown` is.
CREATE FUNCTION shown_as(space uuid, kind text, asked text) RETURNS uuid
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = lists, pg_temp
AS $$
    SELECT shown_id FROM moderated
    WHERE space_id = space AND entity = kind AND row_id = asked AND state = 'shown'
$$;
REVOKE ALL ON FUNCTION shown_as(uuid, text, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION shown_as(uuid, text, text) TO riffle_lists;
ALTER FUNCTION shown_as(uuid, text, text) OWNER TO riffle_lists_definer;
