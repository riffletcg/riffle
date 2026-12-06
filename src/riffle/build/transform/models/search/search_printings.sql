-- Each printing with every printing-level field the search language asks about, and the
-- lowest price it sold at on the newest day each currency and finish has one. Only prices
-- from a source that may be published are shown, so a game no such source prices is built
-- without prices. A nonfoil price is keyed by the currency, any other by the currency and
-- the finish, as usd_foil.
with lowest as (
    select
        prices.product_id,
        lower(prices.currency) || case prices.finish when 'nonfoil' then '' else '_' || prices.finish end as key,
        min(prices.price) as price
    from {{ ref('prices') }} as prices
    inner join {{ source('curation', 'sources') }} as sources
        on sources.source = prices.source and not sources.internal_only
    where prices.kind = 'sell'
    group by prices.product_id, prices.currency, prices.finish, prices.date
    qualify prices.date = max(prices.date) over (partition by prices.product_id, prices.currency, prices.finish)
),

priced as (
    select product_id, map_from_entries(list({'key': key, 'value': cast(price as varchar)} order by key)) as prices
    from lowest
    group by product_id
),

art as (
    select illustration_id, list(distinct tag order by tag) as art_tags
    from {{ ref('art_tags') }}
    group by illustration_id
)

select
    printings.product_id,
    printings.item_id,
    printings.game_id,
    lower(sets.code) as set,
    printings.collector_number as number,
    printings.lang,
    printings.rarity,
    printings.finishes,
    printings.illustration_id,
    coalesce(art.art_tags, []) as art_tags,
    coalesce(products.released_at, sets.released_at) as date,
    coalesce(priced.prices, cast(map() as map(varchar, varchar))) as prices,
    printings.updated_at
from {{ ref('printings') }} as printings
inner join {{ ref('products') }} as products on products.product_id = printings.product_id
left join {{ ref('sets') }} as sets on sets.set_id = products.set_id
left join art on art.illustration_id = printings.illustration_id
left join priced on priced.product_id = printings.product_id
where products.merged_into is null and products.retired_at is null
