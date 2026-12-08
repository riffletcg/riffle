-- Creates the outbox of the area whose migration calls this. An area writes a row in the
-- transaction that makes a change; a relay takes the rows in order, hands each to every
-- consumer, and deletes it once every consumer has taken it.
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
        created_at timestamptz NOT NULL DEFAULT now(),
        -- How many times handing the event over has failed, and when it may be tried next.
        attempts integer NOT NULL DEFAULT 0,
        due_at timestamptz NOT NULL DEFAULT now(),
        -- Until when one relay holds the event while it hands it over. A relay that stops
        -- holds it no longer than this, and another then takes it.
        taken_until timestamptz
    );
    -- A relay takes the oldest event of each user.
    CREATE INDEX outbox_by_user ON outbox (user_id, sequence);
    PERFORM kernel.protect('outbox');
    EXECUTE format('GRANT INSERT ON outbox TO %I', kernel.runtime_role('outbox'));
    EXECUTE format(
        'CREATE POLICY written ON outbox FOR INSERT TO %I WITH CHECK (true)',
        kernel.runtime_role('outbox')
    );
    -- The relay role writes events too, for work that runs as it, such as telling people
    -- that a release met their price alerts.
    GRANT SELECT, INSERT, UPDATE, DELETE ON outbox TO riffle_relay;
    CREATE POLICY relayed ON outbox TO riffle_relay USING (true);
    PERFORM kernel.erasable('outbox', 'user_id = kernel.acting_user()');

    -- Events that failed every attempt, set aside so that they hold back nothing, and kept
    -- for a person to read and, once the cause is fixed, to put back in the outbox.
    CREATE TABLE outbox_dead (
        event_id uuid PRIMARY KEY,
        kind text NOT NULL,
        user_id uuid,
        payload jsonb NOT NULL,
        created_at timestamptz NOT NULL,
        attempts integer NOT NULL,
        -- The code of the last failure.
        failure text NOT NULL,
        set_aside_at timestamptz NOT NULL DEFAULT now()
    );
    PERFORM kernel.protect('outbox_dead');
    GRANT SELECT, INSERT, DELETE ON outbox_dead TO riffle_relay;
    CREATE POLICY relayed ON outbox_dead TO riffle_relay USING (true);
    PERFORM kernel.erasable('outbox_dead', 'user_id = kernel.acting_user()');
END
$$;
