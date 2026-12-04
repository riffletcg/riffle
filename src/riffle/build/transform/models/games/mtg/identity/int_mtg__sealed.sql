-- One sealed product a row for every capture of MTGJSON's file that held it.
with held as (
    select capture_stamp, capture_at, lower(set_code) as set_code, unnest(sealed_products) as product
    from {{ ref('stg_mtgjson__sets__v1') }}
)

select
    held.capture_stamp,
    held.capture_at,
    riffle_id('mtgjson_sealed:' || held.product.uuid) as product_id,
    held.product.uuid as mtgjson_uuid,
    held.set_code,
    sets.set_id,
    held.product.name as name,
    held.product.category as category,
    held.product.subtype as subtype,
    held.product.cardCount as card_count,
    held.product.releaseDate as released_at,
    held.product.identifiers.tcgplayerProductId as tcgplayer_id,
    held.product.identifiers.mcmId as cardmarket_id,
    held.product.contents as contents
from held
left join {{ ref('int_mtg__set_codes') }} as sets on sets.code = held.set_code
where held.product.uuid is not null and held.product.name is not null
