-- Each change Scryfall made to a printing's id, and what the captures say of the two ids:
-- whether the old one was ever held, and whether one capture held both.
with listed as (
    select
        old_scryfall_id as old_id,
        new_scryfall_id as new_id,
        strategy,
        min(capture_at) as recorded_at
    from {{ ref('stg_scryfall__migrations__v1') }}
    where old_scryfall_id is not null
    group by all
),

sighted as (
    select distinct capture_stamp, scryfall_id
    from {{ ref('stg_scryfall__cards__v1') }}
)

select
    listed.old_id,
    listed.new_id,
    listed.strategy,
    listed.recorded_at,
    exists (select 1 from sighted where sighted.scryfall_id = listed.old_id) as old_held,
    exists (
        select 1
        from sighted as old
        inner join sighted as new on new.capture_stamp = old.capture_stamp
        where old.scryfall_id = listed.old_id and new.scryfall_id = listed.new_id
    ) as held_together
from listed
