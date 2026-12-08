-- Each printing with every printing-level field the search language asks about, what
-- collection.csv names it by, and the lowest price it sold at on the newest day each
-- currency and finish has one. Flesh and Blood names a printing by its card id, which it
-- prints as the collector number, its edition, and its art variation, empty for the normal
-- art; Magic prints none of the three, so its rows leave them empty, as collection.csv does.
-- A Magic printing carries its frame, border, and whether it is a promo, as Scryfall gives
-- them, so a lot imported from a list and the website can show which printing it is; other
-- games leave them empty.
-- Only prices from a source that may be published are shown, so a game no such source
-- prices is built without prices. A nonfoil price is keyed by the currency, any other by the
-- currency and the finish, as usd_foil.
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
    case when fab.product_id is not null then printings.collector_number end as card_id,
    fab.edition,
    nullif(fab.art_variation, 'none') as art_variation,
    mtg.frame,
    mtg.border,
    mtg.promo,
    printings.lang,
    printings.rarity,
    printings.finishes,
    printings.illustration_id,
    coalesce(art.art_tags, []) as art_tags,
    coalesce(products.released_at, sets.released_at) as date,
    coalesce(priced.prices, cast(map() as map(varchar, varchar))) as prices,  -- noqa: LT01
    printings.updated_at
from {{ ref('printings') }} as printings
inner join {{ ref('products') }} as products on products.product_id = printings.product_id
left join {{ ref('sets') }} as sets on sets.set_id = products.set_id
left join {{ ref('fab_printings') }} as fab on fab.product_id = printings.product_id
left join {{ ref('mtg_printings') }} as mtg on mtg.product_id = printings.product_id
left join art on art.illustration_id = printings.illustration_id
left join priced on priced.product_id = printings.product_id
where products.merged_into is null and products.retired_at is null
