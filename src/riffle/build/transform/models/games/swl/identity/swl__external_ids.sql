-- Each id a Legion row is known by: the seed it is derived from.
with observed as (
    select distinct
        capture_stamp, 'swl_unit' as source, seed_value as external_id, 'item' as entity, item_id as riffle_id
    from {{ ref('int_swl__units') }}
    union all
    select distinct capture_stamp, 'swl_card', seed_value, 'item', item_id
    from {{ ref('int_swl__upgrades') }}
    union all
    select distinct capture_stamp, 'swl_profile', profile_seed, 'profile', profile_id
    from {{ ref('int_swl__profiles') }}
    union all
    select distinct capture_stamp, 'swl_product', code, 'product', product_id
    from {{ ref('int_swl__kits') }}
    union all
    select distinct
        held.capture_stamp, 'swl_edition', cast(editions.valid_from as varchar), 'edition', editions.edition_id
    from {{ ref('int_swl__editions_held') }} as held
    inner join {{ ref('int_swl__editions') }} as editions on editions.edition_id = held.edition_id
),

clear as (
    select *, 'swl' as game_id from observed
)

{{ seen('clear', ['source', 'external_id'], ref('int_swl__days')) }}
