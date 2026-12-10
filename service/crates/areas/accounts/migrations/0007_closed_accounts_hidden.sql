-- The accounts staff closed and that are not yet erased: what they made public is hidden from
-- everyone else at once, and kept until the sweep erases the account.
GRANT SELECT ON users TO riffle_accounts_definer;
CREATE POLICY defined ON users FOR SELECT TO riffle_accounts_definer USING (true);
CREATE FUNCTION closed_accounts() RETURNS SETOF uuid
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = accounts, pg_temp
AS $$ SELECT user_id FROM users WHERE closed_at IS NOT NULL AND deleted_at IS NULL $$;
REVOKE ALL ON FUNCTION closed_accounts() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION closed_accounts() TO riffle_accounts;
ALTER FUNCTION closed_accounts() OWNER TO riffle_accounts_definer;
CREATE INDEX ON users (user_id) WHERE closed_at IS NOT NULL AND deleted_at IS NULL;
