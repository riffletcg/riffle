-- What a Flesh and Blood card or token is, whatever it is printed on.
with observed as (
    select
        capture_stamp,
        item_id,
        'fab' as game_id,
        component,
        name,
        component <> 'token' as collectible,
        cast(null as varchar) as merged_into
    from {{ ref('int_fab__cards') }}
)

{{ seen('observed', ['item_id'], ref('int_fab__days')) }}
