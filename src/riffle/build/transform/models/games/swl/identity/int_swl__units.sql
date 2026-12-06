-- One unit a row for every state of Legion's catalog, with its Riffle id. A unit is named by
-- its printed title and subtitle, not tied to any edition of the rules; its name in a list
-- is the two joined, as the card prints them.
with held as (
    {{ in_force(ref('stg_legion__units__v1'), ref('int_swl__days')) }}
)

select
    seed_name(title) || ':' || coalesce(seed_name(subtitle), 'none') as seed_value,
    riffle_id('swl_unit:' || seed_value) as item_id,
    title || coalesce(', ' || subtitle, '') as name,
    *
from held
