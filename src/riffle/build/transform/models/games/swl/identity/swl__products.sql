-- What a person can own of Legion: each kit of models, by the publisher's product code.
with observed as (
    select distinct
        capture_stamp,
        product_id,
        'swl' as game_id,
        'kit' as product_type,
        cast(null as varchar) as set_id,
        name,
        ['paper'] as markets,
        released_at,
        cast(null as varchar) as merged_into
    from {{ ref('int_swl__kits') }}
)

{{ seen('observed', ['product_id'], ref('int_swl__days')) }}
