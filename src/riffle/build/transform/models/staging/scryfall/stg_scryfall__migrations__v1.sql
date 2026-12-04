-- One change Scryfall made to a printing's id a row: the old id was folded into the new
-- one, or was deleted and has no new one.
select
    capture_stamp,
    capture_at,
    id as migration_id,
    performed_at,
    migration_strategy as strategy,
    old_scryfall_id,
    new_scryfall_id,
    note
from {{ source('scryfall', 'migrations__v1') }}
