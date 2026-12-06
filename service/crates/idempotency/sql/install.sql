-- Creates the record of idempotency keys for the area whose migration calls this. A row is
-- written in the transaction of the write it belongs to, and holds that write's result.
CREATE OR REPLACE FUNCTION kernel.install_idempotency() RETURNS void
LANGUAGE plpgsql
AS $$
BEGIN
    CREATE TABLE idempotency_keys (
        user_id uuid NOT NULL,
        key text NOT NULL,
        fingerprint text NOT NULL,
        status smallint,
        body jsonb,
        created_at timestamptz NOT NULL DEFAULT now(),
        PRIMARY KEY (user_id, key)
    );
    PERFORM kernel.owned_by_user('idempotency_keys');
    -- A key is kept for a day, which is far longer than any client retries.
    GRANT SELECT, DELETE ON idempotency_keys TO riffle_relay;
    CREATE POLICY expired ON idempotency_keys TO riffle_relay
        USING (created_at < now() - interval '1 day');
END
$$;
