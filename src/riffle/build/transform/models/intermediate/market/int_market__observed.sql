-- Every price a source gives, before it is matched to a product: the vendor, the source's
-- own day, the id the source knows the printing by, its finish, condition, and currency, and
-- the price as the source wrote it. A day is the source's own: where it names one, that day;
-- otherwise the day its capture is stamped, on the source's clock. A price is in its vendor's
-- currency, whichever source carries it, and is never converted.
with priced as (
    select
        'tcgcsv' as source, 'tcgplayer' as vendor, capture_stamp, capture_sha256,
        'tcgplayer' as scheme, tcgplayer_id as external_id, finish,
        'any' as condition_scale, 'any' as condition, 'sell' as kind, price
    from {{ ref('stg_tcgcsv__prices__v1') }}
    union all by name
    select
        'cardmarket' as source, 'cardmarket' as vendor, capture_stamp, capture_sha256,
        'cardmarket' as scheme, cardmarket_id as external_id, finish,
        'any' as condition_scale, 'any' as condition, 'sell' as kind, price
    from {{ ref('stg_cardmarket__price_guide__v1') }}
    union all by name
    select
        'cardkingdom' as source, 'cardkingdom' as vendor, capture_stamp, capture_sha256,
        'scryfall' as scheme, scryfall_id as external_id, finish,
        'cardkingdom' as condition_scale, condition, kind, price, qty
    from {{ ref('stg_cardkingdom__pricelist__v1') }}
    union all by name
    select
        'manapool' as source, 'manapool' as vendor, capture_stamp, capture_sha256,
        'scryfall' as scheme, scryfall_id as external_id, finish,
        'manapool' as condition_scale, 'NM' as condition, 'sell' as kind, price
    from {{ ref('stg_manapool__singles__v1') }}
    union all by name
    select
        'goatbots' as source, 'goatbots' as vendor, prices.capture_stamp, prices.capture_sha256,
        'mtgo' as scheme, prices.mtgo_id as external_id,
        case when cards.foil then 'foil' else 'nonfoil' end as finish,
        'any' as condition_scale, 'any' as condition, 'sell' as kind, prices.price, prices.day
    from {{ ref('stg_goatbots__prices__v1') }} as prices
    left join {{ ref('stg_goatbots__cards__v1') }} as cards on cards.mtgo_id = prices.mtgo_id
    union all by name
    select
        'scryfall' as source, vendor, capture_stamp, capture_sha256,
        'scryfall' as scheme, scryfall_id as external_id, finish,
        'any' as condition_scale, 'any' as condition, 'sell' as kind, price
    from {{ ref('int_market__scryfall_prices') }}
    union all by name
    select
        'mtgjson' as source, prices.vendor, prices.capture_stamp, prices.capture_sha256,
        'mtgjson' as scheme, prices.mtgjson_uuid as external_id, prices.finish,
        'any' as condition_scale, 'any' as condition, prices.kind, prices.price, prices.day
    from {{ ref('stg_mtgjson__prices__v1') }} as prices
    -- MTGJSON carries the prices of more vendors than Riffle keeps.
    inner join {{ source('curation', 'vendors') }} as vendors
        on vendors.vendor = prices.vendor and list_contains(vendors.sources, 'mtgjson')
)

select
    priced.source,
    priced.vendor,
    coalesce(
        priced.day, cast(timezone(coalesce(sources.zone, 'UTC'), cast(priced.capture_stamp as timestamptz)) as date)
    ) as date,
    priced.scheme,
    priced.external_id,
    priced.finish,
    priced.condition_scale,
    priced.condition,
    vendors.currency,
    priced.kind,
    priced.price as written,
    try_cast(priced.price as decimal(18, 6)) as price,
    cast(priced.qty as integer) as qty,
    priced.capture_stamp,
    priced.capture_sha256
from priced
inner join {{ source('curation', 'vendors') }} as vendors on vendors.vendor = priced.vendor
left join {{ source('curation', 'sources') }} as sources on sources.source = priced.source
where priced.external_id is not null
