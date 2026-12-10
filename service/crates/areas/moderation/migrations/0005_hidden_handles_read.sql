-- The handles staff hid are left out wherever the service shows a handle, so the area reads
-- the list as it serves requests.
GRANT SELECT ON hidden_handles TO riffle_moderation;
CREATE POLICY shown ON hidden_handles FOR SELECT TO riffle_moderation USING (true);
