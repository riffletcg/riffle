-- A notice is kept a year after its reader read it, and then swept with what carried it to
-- other channels. A notice never read stays until the account is erased.
CREATE POLICY read_a_year_ago ON deliveries TO riffle_notifications
    USING (kernel.acting_user() IS NULL AND (channel <> 'in_app' OR read_at < now() - interval '1 year'));
