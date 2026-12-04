-- One unit a kit builds a row for every state of Legion's catalog, with the kit's Riffle id,
-- by the publisher's product code.
with held as (
    {{ in_force(ref('stg_legion__kits__v1'), ref('int_swl__days')) }}
)

select
    riffle_id('swl_product:' || code) as product_id,
    riffle_id('swl_unit:' || seed_name(unit_title) || ':' || coalesce(seed_name(unit_subtitle), 'none'))
        as item_id,
    *
from held
