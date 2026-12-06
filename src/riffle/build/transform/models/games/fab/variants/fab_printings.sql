-- Flesh and Blood's own columns for a printing: the edition and art variation that, with
-- the card id, name it.
with observed as (
    select distinct
        capture_stamp,
        product_id,
        'fab' as game_id,
        edition,
        art_variation
    from {{ ref('int_fab__printings') }}
    where product_id is not null
)

{{ seen('observed', ['product_id'], ref('int_fab__days')) }}
