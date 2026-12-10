-- Handles hidden at the request of someone who is not a user, which staff take at once. This
-- is the list the release that names players leaves out, and the service shows none of them.
-- It holds no account's id: who hid a handle is in the staff log.
CREATE TABLE hidden_handles (
    handle text PRIMARY KEY,
    hidden_at timestamptz NOT NULL DEFAULT now()
);
SELECT kernel.protect('hidden_handles');
GRANT SELECT, INSERT ON hidden_handles TO riffle_staff;
CREATE POLICY staff ON hidden_handles TO riffle_staff USING (true) WITH CHECK (true);
