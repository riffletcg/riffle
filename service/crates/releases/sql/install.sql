-- What an area that serves data releases needs: the releases it holds, which one each channel
-- serves, the tables each dataset is loaded into, and the two functions the release load calls
-- to open and drop a release's partitions; and, for every area at once, the newest index
-- loaded from each bucket. An area's migration calls `kernel.install_releases()` once, then
-- `kernel.release_table(dataset, table)` for each partitioned table it loads.

-- A table of released rows: read by the area's role, written by the release load.
CREATE OR REPLACE FUNCTION kernel.released(tbl regclass) RETURNS void
LANGUAGE plpgsql
AS $$
BEGIN
    PERFORM kernel.shared(tbl, 'SELECT');
    EXECUTE format('GRANT SELECT, INSERT, UPDATE, DELETE ON %s TO riffle_release_load', tbl);
    EXECUTE format('CREATE POLICY load ON %s TO riffle_release_load USING (true) WITH CHECK (true)', tbl);
    -- The functions that open and drop partitions run as the owner, which row-level
    -- security holds like everyone.
    EXECUTE format('CREATE POLICY owner ON %s TO %I USING (true) WITH CHECK (true)', tbl, current_user);
END
$$;

-- A partitioned table, by `release`, that a dataset's releases are loaded into.
CREATE OR REPLACE FUNCTION kernel.release_table(dataset text, tbl regclass) RETURNS void
LANGUAGE plpgsql
AS $$
BEGIN
    INSERT INTO release_tables (dataset, tbl) VALUES (dataset, tbl::text);
    PERFORM kernel.released(tbl);
END
$$;

CREATE OR REPLACE FUNCTION kernel.install_releases() RETURNS void
LANGUAGE plpgsql
AS $install$
BEGIN
    EXECUTE format('GRANT USAGE ON SCHEMA %I TO riffle_release_load', current_schema());

    CREATE TABLE releases (
        dataset text NOT NULL,
        release text NOT NULL,
        created timestamptz,
        loaded_at timestamptz NOT NULL DEFAULT now(),
        -- The release's manifest as published, which carries the licence, the
        -- attributions, and the permissions the publish step applied.
        manifest jsonb NOT NULL,
        PRIMARY KEY (dataset, release)
    );
    PERFORM kernel.released('releases');

    -- Which release of each dataset each channel serves. Moving a row here is the swap.
    CREATE TABLE current (
        dataset text NOT NULL,
        channel text NOT NULL,
        release text NOT NULL,
        since timestamptz NOT NULL DEFAULT now(),
        PRIMARY KEY (dataset, channel),
        FOREIGN KEY (dataset, release) REFERENCES releases
    );
    PERFORM kernel.released('current');

    CREATE TABLE release_tables (
        dataset text NOT NULL,
        tbl text PRIMARY KEY
    );
    PERFORM kernel.released('release_tables');

    -- Make the partitions a release loads into, empty. The load cannot create tables, so it
    -- calls this, which runs as the tables' owner and can do nothing else. A release left
    -- half loaded is started again from nothing; the release being served is refused.
    EXECUTE format($open$
        CREATE FUNCTION open_release(of_dataset text, new_release text) RETURNS void
        LANGUAGE plpgsql SECURITY DEFINER SET search_path = %1$I, pg_temp
        AS $body$
        DECLARE
            parent text;
            part text;
        BEGIN
            PERFORM close_release(of_dataset, new_release);
            FOR parent IN SELECT tbl FROM release_tables WHERE dataset = of_dataset LOOP
                part := parent || '_' || substr(md5(new_release), 1, 12);
                EXECUTE format('CREATE TABLE %%I PARTITION OF %%I FOR VALUES IN (%%L)', part, parent, new_release);
                -- Rows are reached through the parent table and its policies, never directly.
                PERFORM kernel.protect(format('%%I.%%I', %1$L, part)::regclass);
            END LOOP;
        END
        $body$
    $open$, current_schema());

    -- Drop a release's partitions and its line. The release a channel serves is refused.
    EXECUTE format($close$
        CREATE FUNCTION close_release(of_dataset text, old_release text) RETURNS void
        LANGUAGE plpgsql SECURITY DEFINER SET search_path = %1$I, pg_temp
        AS $body$
        DECLARE
            parent text;
        BEGIN
            IF EXISTS (SELECT FROM current WHERE dataset = of_dataset AND release = old_release) THEN
                RAISE EXCEPTION 'release %% of %% is being served', old_release, of_dataset
                    USING ERRCODE = 'object_in_use';
            END IF;
            FOR parent IN SELECT tbl FROM release_tables WHERE dataset = of_dataset LOOP
                EXECUTE format('DROP TABLE IF EXISTS %%I', parent || '_' || substr(md5(old_release), 1, 12));
            END LOOP;
            DELETE FROM releases WHERE dataset = of_dataset AND release = old_release;
        END
        $body$
    $close$, current_schema());

    REVOKE ALL ON FUNCTION open_release(text, text), close_release(text, text) FROM PUBLIC;
    GRANT EXECUTE ON FUNCTION open_release(text, text), close_release(text, text) TO riffle_release_load;
END
$install$;

-- The serial of the newest index of each bucket that a release was loaded from, by the bucket's
-- address. The release load refuses an index with a lower one, which is older than what the
-- service has trusted and may have been replayed to serve a release since withdrawn (TUF's rule
-- against rollback). One table for every area, since one index lists every dataset a bucket
-- holds. Running this again changes nothing.
CREATE TABLE IF NOT EXISTS kernel.release_indexes (
    bucket text PRIMARY KEY,
    serial bigint NOT NULL,
    loaded_at timestamptz NOT NULL DEFAULT now()
);
REVOKE ALL ON kernel.release_indexes FROM PUBLIC;
GRANT SELECT, INSERT, UPDATE ON kernel.release_indexes TO riffle_release_load;
