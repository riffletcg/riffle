-- Legion's own columns for a unit: whether an army may hold only one of it.
with observed as (
    select capture_stamp, item_id, 'swl' as game_id, is_unique as one_per_army
    from {{ ref('int_swl__units') }}
)

{{ seen('observed', ['item_id'], ref('int_swl__days')) }}
