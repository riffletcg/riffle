-- The most each field a person writes into a readable row may hold. A row is already at
-- most a mebibyte; these keep one field from taking all of it, and a row over any of them is
-- refused as not in its entity's shape. Each check is added here without reading the table
-- and proved against the rows already kept in the next migration, so no write waits on the
-- scan (ADR 0044).

ALTER TABLE folders ADD CONSTRAINT name_length CHECK (char_length(name) <= 200) NOT VALID;

ALTER TABLE lists ADD CONSTRAINT field_lengths CHECK (
    char_length(name) <= 200 AND char_length(game) <= 64 AND char_length(format) <= 64
) NOT VALID;

ALTER TABLE list_versions ADD CONSTRAINT field_lengths CHECK (
    char_length(name) <= 200 AND char_length(game) <= 64 AND char_length(format) <= 64
    AND char_length(text) <= 262144
) NOT VALID;

ALTER TABLE custom_items ADD CONSTRAINT field_lengths CHECK (
    char_length(name) <= 200 AND char_length(game_id) <= 64 AND char_length(component) <= 64
    AND char_length(based_on_item_id) <= 200
    AND octet_length(faces::text) <= 65536 AND octet_length(costs::text) <= 4096
) NOT VALID;
