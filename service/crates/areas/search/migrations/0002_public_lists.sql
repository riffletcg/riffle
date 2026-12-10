-- A list its owner made public is in the index too, named by its row in its owner's space,
-- which is how the lists area serves it.
ALTER TABLE public_index ADD COLUMN row_id text;
