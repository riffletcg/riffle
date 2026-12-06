-- What each sheet of a pack model holds: a printing in a finish, and how often it is
-- drawn against the rest of its sheet.
with sheets as (
    select capture_stamp, product_id, unnest(map_entries(sheets)) as sheet
    from {{ ref('int_mtg__boosters') }}
),

held as (
    select
        capture_stamp,
        product_id,
        sheet.key as sheet,
        coalesce(sheet.value.foil, false) as foil,
        unnest(map_entries(sheet.value.cards)) as card
    from sheets
),

cards as (
    select mtgjson_uuid, any_value(product_id) as product_id
    from {{ ref('int_mtg__mtgjson_cards') }}
    group by all
),

observed as (
    select
        held.capture_stamp,
        held.product_id,
        held.sheet,
        cards.product_id as contains_id,
        case when held.foil then 'foil' else 'nonfoil' end as finish,
        'mtg' as game_id,
        cast(sum(held.card.value) as integer) as weight
    from held
    inner join cards on cards.mtgjson_uuid = held.card.key
    where cards.product_id is not null
    group by all
)

{{ seen('observed', ['product_id', 'sheet', 'contains_id', 'finish'], ref('int_mtg__mtgjson_days')) }}
