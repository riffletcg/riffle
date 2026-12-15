-- A token or an app's grant is kept a year after it ended, as the security log is, and then
-- swept.
CREATE POLICY ended_a_year_ago ON tokens TO riffle_accounts
    USING (least(revoked_at, expires_at) < now() - interval '1 year');
CREATE POLICY ended_a_year_ago ON grants TO riffle_accounts
    USING (revoked_at < now() - interval '1 year');
