-- What each Legion unit and upgrade costs in points under each edition. A unit is priced at
-- the models its card fields; an upgrade costs the same whichever unit takes it and
-- whatever its size, so its cost is its own and names no models.
with units as (
    select seed_value, max(miniatures) as miniatures
    from {{ ref('int_swl__units') }}
    group by seed_value
),

priced as (
    select
        points.*,
        case points.kind
            when 'unit'
                then 'swl_unit:' || seed_name(points.unit_title) || ':'
                    || coalesce(seed_name(points.unit_subtitle), 'none')
            else 'swl_card:upgrade:' || seed_name(points.upgrade_name)
        end as seed
    from {{ ref('stg_legion__points__v1') }} as points
),

observed as (
    select
        priced.capture_stamp,
        priced.capture_at,
        riffle_id(priced.seed) as item_id,
        riffle_id(priced.seed) as context_id,
        {{ edition_id('swl', 'priced.document') }} as edition_id,
        'points' as cost_type,
        coalesce(units.miniatures, 0) as models_min,
        units.miniatures as models_max,
        'swl' as game_id,
        priced.amount
    from priced
    left join units on 'swl_unit:' || units.seed_value = priced.seed
)

{{ costs_history('observed') }}
