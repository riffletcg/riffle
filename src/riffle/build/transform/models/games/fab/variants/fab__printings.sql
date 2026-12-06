-- What makes one printing of a Flesh and Blood card distinct: its card id, its edition, and
-- its art variation. Its finishes are the foilings the data set lists it in, in the order
-- the game declares them; its rarity and picture are those of the first of them.
with grouped as (
    select
        printing.capture_stamp,
        printing.product_id,
        any_value(printing.item_id) as item_id,
        any_value(printing.set_id) as set_id,
        any_value(printing.printed_id) as collector_number,
        any_value(printing.language_code) as language_code,
        arg_min(printing.rarity, list_position(game.finishes, printing.finish)) as rarity,
        list(printing.finish) as held,
        any_value(game.finishes) as declared,
        any_value(printing.illustration_id) as illustration_id,
        arg_min(printing.image_url, list_position(game.finishes, printing.finish)) as image_url,
        list_sort(list(printing.fabcube_printing_id)) as fabcube_ids,
        list_sort(list_distinct(list(printing.tcgplayer_id) filter (where printing.tcgplayer_id is not null)))
            as tcgplayer_ids
    from {{ ref('int_fab__printings') }} as printing
    cross join (select finishes from {{ source('curation', 'games') }} where game_id = 'fab') as game
    where printing.product_id is not null
    group by printing.capture_stamp, printing.product_id
),

observed as (
    select
        capture_stamp,
        product_id,
        'fab' as game_id,
        item_id,
        set_id,
        collector_number,
        {{ language('fabcube', 'language_code') }} as lang,
        rarity,
        list_filter(declared, lambda finish: list_contains(held, finish)) as finishes,
        illustration_id,
        cast(null as varchar) as frame,
        image_url,
        {{ compact("{'fabcube_ids': fabcube_ids, 'tcgplayer_ids': tcgplayer_ids}") }} as extra
    from grouped
)

{{ seen('observed', ['product_id'], ref('int_fab__days')) }}
