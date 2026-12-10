-- A person may ask search engines not to index their profile and public lists, which the
-- website then sends `noindex` for. Whether an owner asked is read for anyone's public list,
-- whatever their profile shows, so it is answered by a function and not by a policy that
-- would show the rest of the profile.
ALTER TABLE profiles ADD COLUMN search_indexing boolean NOT NULL DEFAULT true;

GRANT SELECT ON profiles TO riffle_social_definer;
CREATE POLICY defined ON profiles FOR SELECT TO riffle_social_definer USING (true);

-- Of some accounts, those who asked search engines not to index their pages.
CREATE FUNCTION unindexed(owners uuid[]) RETURNS SETOF uuid
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = social, pg_temp
AS $$ SELECT user_id FROM profiles WHERE user_id = ANY (owners) AND NOT search_indexing $$;
REVOKE ALL ON FUNCTION unindexed(uuid[]) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION unindexed(uuid[]) TO riffle_social;
ALTER FUNCTION unindexed(uuid[]) OWNER TO riffle_social_definer;
