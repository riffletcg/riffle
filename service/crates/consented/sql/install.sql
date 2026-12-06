-- Creates the consented feed of the area whose migration calls this: the rows people chose
-- to share with Riffle's database, each under its contributor's pseudonym and never a user
-- id, written in the transaction that writes what they share.
--
-- A row is read once every transaction that could still write before it has ended: the
-- reader asks only for rows whose writing transaction is older than every one still open,
-- and resumes after the last transaction and number it read, so a row committed late is
-- never passed over.
CREATE OR REPLACE FUNCTION kernel.install_consented() RETURNS void
LANGUAGE plpgsql
AS $$
BEGIN
    CREATE TABLE consented_rows (
        number bigint GENERATED ALWAYS AS IDENTITY,
        written_by xid8 NOT NULL DEFAULT pg_current_xact_id(),
        kind text NOT NULL,
        schema_version text NOT NULL,
        text_version text NOT NULL,
        contributor text NOT NULL,
        fields jsonb NOT NULL,
        shared_at timestamptz NOT NULL DEFAULT now(),
        PRIMARY KEY (written_by, number)
    );
    PERFORM kernel.shared('consented_rows', 'SELECT, INSERT');
END
$$;
