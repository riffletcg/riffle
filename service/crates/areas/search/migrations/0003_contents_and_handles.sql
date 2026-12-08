-- A public list is found by the names of the cards in its latest version as well, and a
-- profile keeps its handle apart, so that every hit can name its owner's handle while their
-- profile is public.
ALTER TABLE public_index ADD COLUMN contents text NOT NULL DEFAULT '';
ALTER TABLE public_index ADD COLUMN handle text;
ALTER TABLE public_index DROP COLUMN words;
ALTER TABLE public_index ADD COLUMN words tsvector
    GENERATED ALWAYS AS (to_tsvector('simple', title || ' ' || body || ' ' || contents)) STORED;
CREATE INDEX ON public_index USING gin (words);
