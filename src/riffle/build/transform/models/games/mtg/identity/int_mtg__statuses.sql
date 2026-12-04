-- What each card is in each format, for every capture. Legality belongs to the card, but
-- Scryfall marks printings no tournament allows as not legal anywhere, so a card is what
-- its most bound printing says: banned before restricted before legal before not legal.
with said as (
    select capture_stamp, capture_at, item_id, unnest(map_entries(legalities)) as entry
    from {{ ref('int_mtg__printings') }}
)

select
    capture_stamp,
    min(capture_at) as capture_at,
    item_id,
    entry.key as format,
    arg_max(entry.value, {{ mtg_strength('entry.value') }}) as status
from said
group by capture_stamp, item_id, entry.key
