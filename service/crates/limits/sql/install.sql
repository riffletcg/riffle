-- Creates the request counters of the area whose migration calls this: one row per subject
-- and window, counted up by each request.
CREATE OR REPLACE FUNCTION kernel.install_rate_counters() RETURNS void
LANGUAGE plpgsql
AS $$
BEGIN
    CREATE TABLE rate_counters (
        subject text NOT NULL,
        window_start timestamptz NOT NULL,
        count integer NOT NULL,
        PRIMARY KEY (subject, window_start)
    );
    PERFORM kernel.shared('rate_counters', 'SELECT, INSERT, UPDATE');
    GRANT SELECT, DELETE ON rate_counters TO riffle_relay;
    CREATE POLICY past ON rate_counters TO riffle_relay
        USING (window_start < now() - interval '1 day');
END
$$;
