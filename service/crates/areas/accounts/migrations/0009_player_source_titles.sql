-- Each source of the players dataset carries its own name as it writes it, such as `Magic
-- Online`, and the ids of the games its results are of, so a person picking a source to claim a
-- handle reads more than its id. A source loaded before has its id as its name until the next
-- release replaces it.
ALTER TABLE player_sources
    ADD COLUMN title text,
    ADD COLUMN games text[] NOT NULL DEFAULT '{}';
UPDATE player_sources SET title = source;
ALTER TABLE player_sources ALTER COLUMN title SET NOT NULL;
