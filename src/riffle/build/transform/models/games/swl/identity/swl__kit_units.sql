-- Which units each Legion kit builds, and with how many models.
with observed as (
    select capture_stamp, product_id, item_id, 'swl' as game_id, miniatures as models
    from {{ ref('int_swl__kits') }}
    where unit_title is not null
)

{{ seen('observed', ['product_id', 'item_id'], ref('int_swl__days')) }}
