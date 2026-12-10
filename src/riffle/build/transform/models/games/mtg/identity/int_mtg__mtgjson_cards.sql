-- One side of a printing a row, as MTGJSON gives it, for every capture of its file, with
-- the product Scryfall's id for the printing names.
with held as (
    select capture_stamp, capture_at, unnest(cards) as card
    from {{ ref('stg_mtgjson__sets__v1') }}
)

select
    held.capture_stamp,
    held.capture_at,
    held.card.uuid as mtgjson_uuid,
    held.card.identifiers.scryfallId as scryfall_id,
    {{ mtg_id('scryfall', 'held.card.identifiers.scryfallId') }} as product_id,
    coalesce(ascii(held.card.side) - ascii('a'), 0) as face,
    held.card.foreignData as translations
from held
where held.card.uuid is not null
