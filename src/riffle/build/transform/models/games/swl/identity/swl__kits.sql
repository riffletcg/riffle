-- Each Legion kit, with the models it holds.
with observed as (
    select capture_stamp, product_id, 'swl' as game_id, cast(sum(miniatures) as integer) as models
    from {{ ref('int_swl__kits') }}
    group by all
)

{{ seen('observed', ['product_id'], ref('int_swl__days')) }}
