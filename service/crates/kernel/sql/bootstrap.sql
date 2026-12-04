-- What every area's schema relies on. A superuser runs this once per database, and running
-- it again changes nothing.

CREATE SCHEMA IF NOT EXISTS kernel;
GRANT USAGE ON SCHEMA kernel TO PUBLIC;

-- Who a transaction acts for. The service sets these for one transaction at a time, so a
-- pooled connection never carries one request's identity into the next.
CREATE OR REPLACE FUNCTION kernel.acting_user() RETURNS uuid
LANGUAGE sql STABLE PARALLEL SAFE
AS $$ SELECT nullif(current_setting('riffle.user_id', true), '')::uuid $$;

CREATE OR REPLACE FUNCTION kernel.acting_space() RETURNS uuid
LANGUAGE sql STABLE PARALLEL SAFE
AS $$ SELECT nullif(current_setting('riffle.space_id', true), '')::uuid $$;

-- The groups the acting user is in, as the area that keeps groups said at the start of the
-- transaction. A policy that lets a group's members read a row compares the row's group with
-- these.
CREATE OR REPLACE FUNCTION kernel.acting_groups() RETURNS uuid[]
LANGUAGE sql STABLE PARALLEL SAFE
AS $$ SELECT coalesce(nullif(current_setting('riffle.groups', true), ''), '{}')::uuid[] $$;

-- The digest of a secret the caller presented (a session token, a sign-in link, a ceremony
-- id). A policy that compares a row with it shows the row only to whoever holds the secret.
CREATE OR REPLACE FUNCTION kernel.presented() RETURNS text
LANGUAGE sql STABLE PARALLEL SAFE
AS $$ SELECT nullif(current_setting('riffle.presented', true), '') $$;

-- Whether the transaction is carrying out a moderation decision, which reaches a shown text
-- whoever wrote it. The service sets it only on the path a decision takes.
CREATE OR REPLACE FUNCTION kernel.moderating() RETURNS boolean
LANGUAGE sql STABLE PARALLEL SAFE
AS $$ SELECT coalesce(current_setting('riffle.moderating', true), '') = 'on' $$;

-- The role that serves requests for the area a table belongs to.
CREATE OR REPLACE FUNCTION kernel.runtime_role(tbl regclass) RETURNS name
LANGUAGE sql STABLE
AS $$ SELECT ('riffle_' || relnamespace::regnamespace::text)::name FROM pg_class WHERE oid = tbl $$;

-- Row-level security on, for the table's owner too.
CREATE OR REPLACE FUNCTION kernel.protect(tbl regclass) RETURNS void
LANGUAGE plpgsql
AS $$
BEGIN
    EXECUTE format('ALTER TABLE %s ENABLE ROW LEVEL SECURITY', tbl);
    EXECUTE format('ALTER TABLE %s FORCE ROW LEVEL SECURITY', tbl);
END
$$;

-- A table of rows that each belong to one account or one space: the area's runtime role
-- reads and writes only the acting one's rows, and the erasure role reads and deletes only
-- the rows of the account it is erasing.
CREATE OR REPLACE FUNCTION kernel.owned(tbl regclass, owner_column name, acting text) RETURNS void
LANGUAGE plpgsql
AS $$
BEGIN
    PERFORM kernel.protect(tbl);
    EXECUTE format('GRANT SELECT, INSERT, UPDATE, DELETE ON %s TO %I', tbl, kernel.runtime_role(tbl));
    EXECUTE format(
        'CREATE POLICY owned ON %s TO %I USING (%I = %s) WITH CHECK (%I = %s)',
        tbl, kernel.runtime_role(tbl), owner_column, acting, owner_column, acting
    );
    PERFORM kernel.erasable(tbl, format('%I = %s', owner_column, acting));
END
$$;

CREATE OR REPLACE FUNCTION kernel.owned_by_user(tbl regclass, owner_column name DEFAULT 'user_id') RETURNS void
LANGUAGE sql
AS $$ SELECT kernel.owned(tbl, owner_column, 'kernel.acting_user()') $$;

CREATE OR REPLACE FUNCTION kernel.owned_by_space(tbl regclass, owner_column name DEFAULT 'space_id') RETURNS void
LANGUAGE sql
AS $$ SELECT kernel.owned(tbl, owner_column, 'kernel.acting_space()') $$;

-- Lets the erasure role read, change, and delete the rows a condition admits, and no others.
CREATE OR REPLACE FUNCTION kernel.erasable(tbl regclass, condition text) RETURNS void
LANGUAGE plpgsql
AS $$
BEGIN
    EXECUTE format('GRANT SELECT, UPDATE, DELETE ON %s TO riffle_erasure', tbl);
    EXECUTE format('CREATE POLICY erasure ON %s TO riffle_erasure USING (%s)', tbl, condition);
END
$$;

-- A table with no person's rows in it: the area's runtime role gets the privileges named
-- and sees every row.
CREATE OR REPLACE FUNCTION kernel.shared(tbl regclass, privileges text) RETURNS void
LANGUAGE plpgsql
AS $$
BEGIN
    PERFORM kernel.protect(tbl);
    EXECUTE format('GRANT %s ON %s TO %I', privileges, tbl, kernel.runtime_role(tbl));
    EXECUTE format(
        'CREATE POLICY shared ON %s TO %I USING (true) WITH CHECK (true)',
        tbl, kernel.runtime_role(tbl)
    );
END
$$;

-- Lets a moderation decision read, hide, restore, and remove a table's shown text.
CREATE OR REPLACE FUNCTION kernel.moderated(tbl regclass) RETURNS void
LANGUAGE plpgsql
AS $$
BEGIN
    EXECUTE format(
        'CREATE POLICY moderated ON %s TO %I USING (kernel.moderating())', tbl, kernel.runtime_role(tbl)
    );
END
$$;
