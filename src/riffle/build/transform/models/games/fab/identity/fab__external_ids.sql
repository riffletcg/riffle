-- Each id a Flesh and Blood row is known by: the seed it is derived from, and the data
-- set's own ids for its cards and for each of its printings in one foiling.
with observed as (
    select distinct
        capture_stamp, 'fab_card' as source, seed_value as external_id, 'item' as entity, item_id as riffle_id
    from {{ ref('int_fab__cards') }}
    union all
    select distinct capture_stamp, 'fabcube', fabcube_id, 'item', item_id
    from {{ ref('int_fab__cards') }}
    union all
    select distinct capture_stamp, 'fab_printing', product_seed, 'product', product_id
    from {{ ref('int_fab__printings') }}
    where product_id is not null
    union all
    select distinct capture_stamp, 'fabcube_printing', fabcube_printing_id, 'product', product_id
    from {{ ref('int_fab__printings') }}
    where product_id is not null and fabcube_printing_id is not null
    union all
    select distinct capture_stamp, 'fab_illustration', illustration_seed, 'illustration', illustration_id
    from {{ ref('int_fab__printings') }}
    where illustration_id is not null and product_id is not null
    union all
    select distinct capture_stamp, 'fab_set', code, 'set', set_id
    from {{ ref('int_fab__sets') }}
),

-- An id two rows would claim is left out; the seed checks say why.
clear as (
    select *, 'fab' as game_id
    from observed
    qualify count(distinct riffle_id) over (partition by capture_stamp, source, external_id) = 1
)

{{ seen('clear', ['source', 'external_id'], ref('int_fab__days')) }}
