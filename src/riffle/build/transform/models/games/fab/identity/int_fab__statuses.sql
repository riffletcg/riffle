-- What each card is in each format the data set speaks of, for every capture. A banned or
-- suspended card is banned; a hero that has become a Living Legend is no longer legal; a
-- card restricted in a format is restricted there.
with said as (
    select capture_stamp, capture_at, item_id, unnest(map_entries(said)) as entry
    from {{ ref('int_fab__cards') }}
)

select
    capture_stamp,
    capture_at,
    item_id,
    entry.key as format,
    case
        when coalesce(entry.value[2], false) or coalesce(entry.value[3], false) then 'banned'
        when coalesce(entry.value[4], false) then 'not_legal'
        when coalesce(entry.value[5], false) then 'restricted'
        when coalesce(entry.value[1], false) then 'legal'
        else 'not_legal'
    end as status
from said
