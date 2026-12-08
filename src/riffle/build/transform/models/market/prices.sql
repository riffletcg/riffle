-- Every price kept, by the source's own day: a vendor's price of a product in one finish,
-- language, and condition, in the vendor's currency, as a sale or a purchase. A price that
-- is empty, not a number, or not above zero is no price. Where a source gave one key more
-- than once, its newest capture is kept, and within it the lowest price a vendor sells at
-- and the highest it buys at, with the quantities added. A row is never converted into
-- another currency and never carried to a day its source did not give.
with matched as (
    select
        observed.*,
        ids.riffle_id as product_id,
        ids.game_id,
        coalesce(printings.lang, 'und') as lang
    from {{ ref('int_market__observed') }} as observed
    inner join {{ ref('external_ids') }} as ids
        on ids.source = observed.scheme and ids.external_id = observed.external_id and ids.entity = 'product'
    left join {{ ref('printings') }} as printings on printings.product_id = ids.riffle_id
    where observed.price > 0
),

newest as (
    select *
    from matched
    qualify capture_stamp = max(capture_stamp) over (
            partition by date, vendor, source, product_id, finish, lang, condition, currency, kind
        )
)

select
    date,
    vendor,
    source,
    product_id,
    finish,
    lang,
    condition_scale,
    condition,
    currency,
    kind,
    case kind when 'buy' then max(price) else min(price) end as price,
    cast(sum(qty) as integer) as qty,
    case kind when 'buy' then arg_max(capture_sha256, price) else arg_min(capture_sha256, price) end
        as capture_sha256,
    game_id,
    max(capture_stamp) as updated_at
from newest
group by date, vendor, source, product_id, finish, lang, condition_scale, condition, currency, kind, game_id
