-- Accuracy: each item of a fixed list curation keeps is in the catalog under its name, in
-- its set, and with its number where the list gives one.
{{ config(meta={'gate': 'known_items_wrong'}) }}
select known.game_id, known.name, known.set_code, known.collector_number
from {{ source('curation', 'known_items') }} as known
where not exists (
        select 1
        from {{ ref('printings') }} as printings
        inner join {{ ref('items') }} as items on items.item_id = printings.item_id
        inner join {{ ref('products') }} as products on products.product_id = printings.product_id
        inner join {{ ref('sets') }} as sets on sets.set_id = products.set_id
        where items.game_id = known.game_id
            and items.name = known.name
            and sets.code = known.set_code
            and (known.collector_number is null or printings.collector_number = known.collector_number)
    )
