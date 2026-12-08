-- Staff close an account that breaks the content policy or the law, and say why. Its owner may
-- still sign in, read why, and export their data until the account is erased, as their own
-- request would erase it, on the day `erase_after` names.
ALTER TABLE users
    ADD COLUMN closed_at timestamptz,
    ADD COLUMN closed_reason text CHECK (char_length(closed_reason) BETWEEN 1 AND 2000),
    ADD COLUMN erase_after timestamptz,
    ADD CONSTRAINT closed_with_a_reason
        CHECK (num_nonnulls(closed_at, closed_reason, erase_after) IN (0, 3));

-- The sweep reads the closed accounts whose day has come, to erase them.
CREATE POLICY closure_ended ON users FOR SELECT TO riffle_accounts USING (erase_after < now());
