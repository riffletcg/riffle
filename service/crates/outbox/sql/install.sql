-- Creates the outbox of the area whose migration calls this. An area writes a row in the
-- transaction that makes a change; the relay reads the rows in order and deletes each once
-- every consumer has taken it.
CREATE OR REPLACE FUNCTION kernel.install_outbox() RETURNS void
LANGUAGE plpgsql
AS $$
BEGIN
    CREATE TABLE outbox (
        sequence bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
        event_id uuid NOT NULL UNIQUE,
        kind text NOT NULL,
        user_id uuid,
        payload jsonb NOT NULL,
        created_at timestamptz NOT NULL DEFAULT now()
    );
    PERFORM kernel.protect('outbox');
    EXECUTE format('GRANT INSERT ON outbox TO %I', kernel.runtime_role('outbox'));
    EXECUTE format(
        'CREATE POLICY written ON outbox FOR INSERT TO %I WITH CHECK (true)',
        kernel.runtime_role('outbox')
    );
    -- Reading rows under a lock, so two relays never deliver one event, needs UPDATE.
    GRANT SELECT, UPDATE, DELETE ON outbox TO riffle_relay;
    CREATE POLICY relayed ON outbox TO riffle_relay USING (true);
    PERFORM kernel.erasable('outbox', 'user_id = kernel.acting_user()');
END
$$;
