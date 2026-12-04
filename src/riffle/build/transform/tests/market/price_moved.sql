-- Accuracy: a price is within the curated factor of the same price on the day its source
-- gave it before, up or down. A price with no day before it has nothing to compare with.
{{ config(meta={'gate': 'price_moved'}) }}
with paired as (
    select
        *,
        lag(price) over (
            partition by vendor, source, product_id, finish, lang, condition, currency, kind order by date
        ) as before
    from {{ ref('prices') }}
)

select date, vendor, source, product_id, finish, kind, before, price
from paired
where before is not null
    and (price > before * {{ threshold('price_moved') }} or price * {{ threshold('price_moved') }} < before)
