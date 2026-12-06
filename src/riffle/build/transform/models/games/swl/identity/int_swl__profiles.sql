-- Every profile a Legion item has, for every capture of the units and upgrades files: a
-- unit's statistics, named for the unit, and each weapon a unit or an upgrade carries. A
-- weapon is one profile, by its name, whatever carries it.
with weapons as (
    select capture_stamp, item_id, unnest(weapons) as weapon from {{ ref('int_swl__units') }}
    union all
    select capture_stamp, item_id, unnest(weapons) as weapon from {{ ref('int_swl__upgrades') }}
)

select
    capture_stamp,
    item_id,
    'unit:' || seed_value as profile_seed,
    riffle_id('swl_profile:' || profile_seed) as profile_id,
    'Unit' as profile_type,
    name,
    {{ compact('stats') }} as characteristics,
    miniatures as count
from {{ ref('int_swl__units') }}

union all

select
    capture_stamp,
    item_id,
    'weapon:' || seed_name(weapon.name) as profile_seed,
    riffle_id('swl_profile:' || profile_seed) as profile_id,
    'Weapon' as profile_type,
    weapon.name,
    {{ compact('weapon') }} as characteristics,
    cast(null as integer) as count
from weapons
