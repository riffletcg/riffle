-- The product each lot of the owner's collection is a copy of, in the catalog the build
-- serves: by its Scryfall id, or else by its set, number, and language.
with lots as (
    select distinct lot, scryfall_id, set_code, collector_number, coalesce(lang, 'en') as lang
    from {{ ref('int_private__lots') }}
),

by_number as (
    select
        lower(sets.code) as set_code,
        printings.collector_number,
        printings.lang,
        min(printings.product_id) as product_id
    from {{ source('served_catalog', 'printings') }} as printings
    inner join {{ source('served_catalog', 'products') }} as products on products.product_id = printings.product_id
    inner join {{ source('served_catalog', 'sets') }} as sets on sets.set_id = products.set_id
    group by all
)

select lots.lot, coalesce(ids.riffle_id, by_number.product_id) as product_id
from lots
left join {{ source('served_catalog', 'external_ids') }} as ids
    on ids.source = 'scryfall' and ids.external_id = lots.scryfall_id and ids.entity = 'product'
left join by_number
    on by_number.set_code = lots.set_code
        and by_number.collector_number = lots.collector_number
        and by_number.lang = lots.lang
