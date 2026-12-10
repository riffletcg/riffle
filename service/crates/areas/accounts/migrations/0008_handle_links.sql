-- A verified claim links its handle's results to the claimant's profile, and decides for its
-- handle, so a handle has one verified claim at most. Verifying a claim takes the handle from
-- any claim verified before, which is hidden again, since the code on the profile page is now
-- someone else's. Dropping a claim drops its link with it.
CREATE UNIQUE INDEX handle_claims_verified ON handle_claims (source, handle) WHERE state = 'verified';

GRANT UPDATE (state, verified_at) ON handle_claims TO riffle_accounts_definer;
CREATE POLICY verifies ON handle_claims FOR UPDATE TO riffle_accounts_definer USING (true) WITH CHECK (true);

-- Verify the acting user's claim, once the service found its code on the handle's profile page,
-- and give the users whose verified claim of the handle it took, so each can be told.
CREATE FUNCTION verify_claim(of_claim uuid) RETURNS SETOF uuid
LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path = accounts, pg_temp
AS $$
BEGIN
    RETURN QUERY
    UPDATE handle_claims other SET state = 'hidden', verified_at = NULL
    FROM handle_claims mine
    WHERE mine.claim_id = of_claim AND mine.user_id = kernel.acting_user()
      AND other.source = mine.source AND other.handle = mine.handle
      AND other.claim_id <> mine.claim_id AND other.state = 'verified'
    RETURNING other.user_id;
    UPDATE handle_claims SET state = 'verified', verified_at = now()
    WHERE claim_id = of_claim AND user_id = kernel.acting_user();
END
$$;
REVOKE ALL ON FUNCTION verify_claim(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION verify_claim(uuid) TO riffle_accounts;
ALTER FUNCTION verify_claim(uuid) OWNER TO riffle_accounts_definer;

-- The user whose verified claim links a handle's results to their profile, if anyone's does.
CREATE FUNCTION handle_claimant(of_source text, of_handle text) RETURNS uuid
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = accounts, pg_temp
AS $$
    SELECT user_id FROM handle_claims
    WHERE source = of_source AND handle = of_handle AND state = 'verified'
$$;
REVOKE ALL ON FUNCTION handle_claimant(text, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION handle_claimant(text, text) TO riffle_accounts;
ALTER FUNCTION handle_claimant(text, text) OWNER TO riffle_accounts_definer;
