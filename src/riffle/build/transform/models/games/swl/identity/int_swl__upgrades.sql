-- One upgrade card a row for every state of Legion's catalog, with its Riffle id: the card's
-- type and its printed name.
with held as (
    {{ in_force(ref('stg_legion__upgrades__v1'), ref('int_swl__days')) }}
)

select
    'upgrade:' || seed_name(name) as seed_value,
    riffle_id('swl_card:' || seed_value) as item_id,
    *
from held
