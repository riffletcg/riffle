-- Search: an index of what people have made public. The catalog is searched in memory with
-- the core's search language, so it has no table here.

SELECT kernel.install_rate_counters();

-- One row per public thing, written from the events of the area that owns it. Everything
-- here is already public, so the area's role sees every row; whose it is is kept so an
-- erasure can find a person's rows.
CREATE TABLE public_index (
    kind text NOT NULL,
    id uuid NOT NULL,
    user_id uuid NOT NULL,
    title text NOT NULL,
    body text NOT NULL DEFAULT '',
    words tsvector GENERATED ALWAYS AS (to_tsvector('simple', title || ' ' || body)) STORED,
    PRIMARY KEY (kind, id)
);
CREATE INDEX ON public_index USING gin (words);
SELECT kernel.shared('public_index', 'SELECT, INSERT, UPDATE, DELETE');
SELECT kernel.erasable('public_index', 'user_id = kernel.acting_user()');
