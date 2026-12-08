-- Every id a source knows a row of Magic's by, for every capture that says so: Scryfall's
-- own ids, which the rows are derived from, and the ids of other sources that Scryfall and
-- MTGJSON carry. `feed` says whose captures a claim is dated by.
with printings as (
    select * from {{ ref('int_mtg__printings') }}
),

scryfall as (
    select capture_stamp, 'scryfall' as source, scryfall_id as external_id, 'product' as entity, product_id as riffle_id
    from printings
    union all
    select capture_stamp, 'scryfall_oracle', scryfall_oracle_id, 'item', item_id from printings
    union all
    select capture_stamp, 'scryfall_set', scryfall_set_id, 'set', set_id from printings
    union all
    select capture_stamp, 'mtgo', cast(mtgo_id as varchar), 'product', product_id from printings
    union all
    select capture_stamp, 'mtgo', cast(mtgo_foil_id as varchar), 'product', product_id from printings
    union all
    select capture_stamp, 'arena', cast(arena_id as varchar), 'product', product_id from printings
    union all
    select capture_stamp, 'tcgplayer', cast(tcgplayer_id as varchar), 'product', product_id from printings
    union all
    select capture_stamp, 'tcgplayer', cast(tcgplayer_etched_id as varchar), 'product', product_id from printings
    union all
    select capture_stamp, 'cardmarket', cast(cardmarket_id as varchar), 'product', product_id from printings
    union all
    select capture_stamp, 'multiverse', cast(unnest(multiverse_ids) as varchar), 'product', product_id from printings
),

illustrated as (
    select
        capture_stamp,
        unnest(list_concat(
            [scryfall_illustration_id], list_transform(coalesce(faces, []), lambda face: face.illustration_id)
        )) as scryfall_illustration_id
    from printings
),

mtgjson as (
    select capture_stamp, 'mtgjson' as source, mtgjson_uuid as external_id, 'product' as entity, product_id as riffle_id
    from {{ ref('int_mtg__mtgjson_cards') }} as cards
    where cards.product_id in (select printings.product_id from printings)
    union all
    select capture_stamp, 'mtgjson_sealed', mtgjson_uuid, 'product', product_id from {{ ref('int_mtg__sealed') }}
    union all
    select capture_stamp, 'tcgplayer', tcgplayer_id, 'product', product_id from {{ ref('int_mtg__sealed') }}
    union all
    select capture_stamp, 'cardmarket', cardmarket_id, 'product', product_id from {{ ref('int_mtg__sealed') }}
),

claimed as (
    select 'scryfall' as feed, * from scryfall
    union all
    select
        'scryfall' as feed,
        capture_stamp,
        'scryfall_illustration' as source,
        scryfall_illustration_id as external_id,
        'illustration' as entity,
        {{ mtg_id('scryfall_illustration', 'scryfall_illustration_id') }} as riffle_id
    from illustrated
    union all
    select 'mtgjson' as feed, * from mtgjson
),

settled as (
    select source, external_id, riffle_id(seed) as riffle_id
    from {{ source('curation', 'external_ids') }}
)

-- An id a person settled by hand belongs to the row they named and to no other.
select distinct claimed.*
from claimed
left join settled on settled.source = claimed.source and settled.external_id = claimed.external_id
where claimed.external_id is not null
    and claimed.riffle_id is not null
    and (settled.riffle_id is null or settled.riffle_id = claimed.riffle_id)
