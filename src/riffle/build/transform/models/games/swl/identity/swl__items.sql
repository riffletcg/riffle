-- What a Legion list can hold: its units and its upgrade cards.
with observed as (
    select
        capture_stamp, item_id, 'swl' as game_id, 'unit' as component, name, true as collectible,
        cast(null as varchar) as merged_into
    from {{ ref('int_swl__units') }}
    union all
    select capture_stamp, item_id, 'swl', 'upgrade', name, true, null
    from {{ ref('int_swl__upgrades') }}
)

{{ seen('observed', ['item_id'], ref('int_swl__days')) }}
