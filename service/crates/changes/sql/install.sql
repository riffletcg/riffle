-- The server half of sync, as far as the database holds it.
--
-- Each space has one sequence, shared by every area whose rows sync: a change takes the next
-- number under a lock on its space, inside the transaction of the area that applies it, so
-- two changes to one space never take the same number and never commit out of order. The
-- sequence lives here, in a schema of its own, and is reached only through the functions
-- below, each of which acts for the space the transaction acts for. Running this again
-- changes nothing.

CREATE SCHEMA IF NOT EXISTS changes;
GRANT USAGE ON SCHEMA changes TO PUBLIC;

CREATE TABLE IF NOT EXISTS changes.spaces (
    space_id uuid PRIMARY KEY,
    -- The number of the last change the space accepted.
    number bigint NOT NULL DEFAULT 0,
    -- The highest number among the deletions no longer kept: a device that has seen less
    -- must download the space again.
    forgotten bigint NOT NULL DEFAULT 0,
    -- The account that owned the space was erased; only this mark is kept, so a device
    -- that comes back is told.
    erased boolean NOT NULL DEFAULT false,
    -- The bytes of the payloads the space's rows stand on, which the quota holds it to.
    bytes bigint NOT NULL DEFAULT 0
);
REVOKE ALL ON changes.spaces FROM PUBLIC;

-- Hold the acting space's sequence until the transaction ends, and say where it stands.
CREATE OR REPLACE FUNCTION changes.hold(OUT number bigint, OUT forgotten bigint, OUT erased boolean,
    OUT bytes bigint)
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path = changes, pg_temp
AS $$
    INSERT INTO spaces (space_id) VALUES (kernel.acting_space())
    ON CONFLICT (space_id) DO UPDATE SET number = spaces.number
    RETURNING number, forgotten, erased, bytes
$$;

-- Where the acting space stands, without holding it.
CREATE OR REPLACE FUNCTION changes.standing(OUT number bigint, OUT forgotten bigint, OUT erased boolean,
    OUT bytes bigint)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = changes, pg_temp
AS $$
    SELECT coalesce(max(number), 0), coalesce(max(forgotten), 0), coalesce(bool_or(erased), false),
        coalesce(max(bytes), 0)
    FROM spaces WHERE space_id = kernel.acting_space()
$$;

-- Take the next number in the acting space's sequence.
CREATE OR REPLACE FUNCTION changes.advance() RETURNS bigint
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path = changes, pg_temp
AS $$
    UPDATE spaces SET number = number + 1 WHERE space_id = kernel.acting_space() RETURNING number
$$;

-- Count bytes the acting space's rows grew by, or, when negative, shrank by.
CREATE OR REPLACE FUNCTION changes.store(grown bigint) RETURNS void
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path = changes, pg_temp
AS $$ UPDATE spaces SET bytes = bytes + grown WHERE space_id = kernel.acting_space() $$;

-- Record that the acting space's changes up to a number are no longer kept, as when the plain
-- copies of a set its owner stopped letting the service read are erased.
CREATE OR REPLACE FUNCTION changes.let_go(upto bigint) RETURNS void
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path = changes, pg_temp
AS $$ UPDATE spaces SET forgotten = greatest(forgotten, upto) WHERE space_id = kernel.acting_space() $$;

-- Whether the account that owned a space was erased, which anyone may ask of a space's id.
CREATE OR REPLACE FUNCTION changes.erased(asked uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = changes, pg_temp
AS $$ SELECT EXISTS (SELECT FROM spaces WHERE space_id = asked AND erased) $$;

-- Mark the acting space as erased. Only the erasure calls it.
CREATE OR REPLACE FUNCTION changes.erase() RETURNS void
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path = changes, pg_temp
AS $$
    INSERT INTO spaces (space_id, erased) VALUES (kernel.acting_space(), true)
    ON CONFLICT (space_id) DO UPDATE SET erased = true
$$;

-- Record that a space's deletions up to a number are no longer kept. Only the sweep calls it.
CREATE OR REPLACE FUNCTION changes.forget(space uuid, upto bigint) RETURNS void
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path = changes, pg_temp
AS $$ UPDATE spaces SET forgotten = greatest(forgotten, upto) WHERE space_id = space $$;

REVOKE ALL ON FUNCTION changes.hold(), changes.standing(), changes.advance(), changes.store(bigint),
    changes.let_go(bigint), changes.erased(uuid), changes.erase(), changes.forget(uuid, bigint) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION changes.hold(), changes.standing(), changes.advance(), changes.store(bigint),
    changes.let_go(bigint), changes.erased(uuid) TO PUBLIC;
GRANT EXECUTE ON FUNCTION changes.erase() TO riffle_erasure;
GRANT EXECUTE ON FUNCTION changes.forget(uuid, bigint) TO riffle_relay;

-- Creates the change log of the area whose migration calls this, with the deletions it
-- keeps, the lots its changes used up, and the rows whose plain copy was erased.
CREATE OR REPLACE FUNCTION kernel.install_changes() RETURNS void
LANGUAGE plpgsql
AS $$
BEGIN
    CREATE TABLE change_log (
        space_id uuid NOT NULL,
        number bigint NOT NULL,
        -- Made on the device, and the change's idempotency key within the space.
        change_id text NOT NULL,
        entity text NOT NULL,
        row_id text NOT NULL,
        base_version integer,
        version integer NOT NULL,
        operation text NOT NULL,
        key_id text,
        -- Ciphertext the service cannot read, or the row's JSON for a set made readable.
        payload text,
        protocol_version integer NOT NULL,
        client_version text NOT NULL,
        core_version text NOT NULL,
        accepted_at timestamptz NOT NULL DEFAULT now(),
        PRIMARY KEY (space_id, number),
        UNIQUE (space_id, change_id)
    );
    PERFORM kernel.owned_by_space('change_log');
    GRANT SELECT, DELETE ON change_log TO riffle_relay;
    CREATE POLICY swept ON change_log TO riffle_relay USING (operation = 'delete');

    CREATE TABLE tombstones (
        space_id uuid NOT NULL,
        entity text NOT NULL,
        row_id text NOT NULL,
        number bigint NOT NULL,
        deleted_at timestamptz NOT NULL DEFAULT now(),
        PRIMARY KEY (space_id, entity, row_id)
    );
    PERFORM kernel.owned_by_space('tombstones');
    GRANT SELECT, DELETE ON tombstones TO riffle_relay;
    CREATE POLICY swept ON tombstones TO riffle_relay USING (true);

    CREATE TABLE consumed (
        space_id uuid NOT NULL,
        holding_id text NOT NULL,
        number bigint NOT NULL,
        PRIMARY KEY (space_id, holding_id)
    );
    PERFORM kernel.owned_by_space('consumed');

    -- A row its owner stopped letting the service read, whose plain copy was erased: only its
    -- place is kept, so the first change a device sends for it is taken as the row sealed
    -- again, never as a change to a row that is gone.
    CREATE TABLE unsealed (
        space_id uuid NOT NULL,
        entity text NOT NULL,
        row_id text NOT NULL,
        version integer NOT NULL,
        number bigint NOT NULL,
        PRIMARY KEY (space_id, entity, row_id)
    );
    PERFORM kernel.owned_by_space('unsealed');
END
$$;

-- Lets the sweep compact the change log of the area whose migration calls this: a change
-- that a later change to the same row superseded goes once the later one is as old as a
-- deletion is kept, as the deletion's own change does. The sweep reads only where each change
-- stands, never what it carried.
CREATE OR REPLACE FUNCTION kernel.compact_changes() RETURNS void
LANGUAGE plpgsql
AS $$
BEGIN
    CREATE INDEX change_log_rows ON change_log (space_id, entity, row_id, number);
    REVOKE SELECT ON change_log FROM riffle_relay;
    GRANT SELECT (space_id, number, entity, row_id, operation, accepted_at) ON change_log TO riffle_relay;
    DROP POLICY swept ON change_log;
    CREATE POLICY swept ON change_log TO riffle_relay USING (true);
END
$$;

-- Makes a table of rows that sync: rows of one space, each either sealed (a key id and
-- ciphertext, every other column empty) or readable (its columns, the required ones
-- present), never both. The table has the columns `space_id`, `row_id`, `version`,
-- `number`, `updated_at`, `key_id`, and `ciphertext` besides its own.
CREATE OR REPLACE FUNCTION kernel.synced(tbl regclass, required text[]) RETURNS void
LANGUAGE plpgsql
AS $$
DECLARE
    own text;
BEGIN
    SELECT string_agg(format('%I IS NULL', attname), ' AND ')
    INTO own
    FROM pg_attribute
    WHERE attrelid = tbl AND attnum > 0 AND NOT attisdropped
      AND attname NOT IN ('space_id', 'row_id', 'version', 'number', 'updated_at', 'key_id', 'ciphertext');
    EXECUTE format(
        'ALTER TABLE %s ADD CONSTRAINT sealed_or_readable CHECK ('
        '(key_id IS NOT NULL AND ciphertext IS NOT NULL AND %s) OR '
        '(key_id IS NULL AND ciphertext IS NULL AND %s))',
        tbl,
        coalesce(own, 'true'),
        coalesce((SELECT string_agg(format('%I IS NOT NULL', name), ' AND ') FROM unnest(required) AS name), 'true')
    );
    PERFORM kernel.owned_by_space(tbl);
END
$$;
