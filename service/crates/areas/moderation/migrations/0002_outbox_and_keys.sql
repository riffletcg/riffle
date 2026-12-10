-- A decision commits whole: the queue entry or notice it settles, the reports on the text,
-- the author's notice, and the hiding, restoring, or removing of the text where it lives,
-- which the relay carries to that area. Staff decide through their own role, so it may write
-- events too. And each write a client may send again keeps its first result under the
-- client's key (ADR 0044), staff's decisions included.

SELECT kernel.install_outbox();
GRANT INSERT ON outbox TO riffle_staff;
CREATE POLICY staff_written ON outbox FOR INSERT TO riffle_staff WITH CHECK (true);

SELECT kernel.install_idempotency();
GRANT SELECT, INSERT, UPDATE ON idempotency_keys TO riffle_staff;
CREATE POLICY staff_own ON idempotency_keys TO riffle_staff
    USING (user_id = kernel.acting_user())
    WITH CHECK (user_id = kernel.acting_user());
