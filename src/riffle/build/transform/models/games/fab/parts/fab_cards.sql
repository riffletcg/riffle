-- Flesh and Blood's own columns for a card: its pitch, its numbers, and its type line read
-- into classes, talents, card types, and subtypes, which a format's hero and class rules
-- read. A young hero has the subtype young.
with observed as (
    select
        capture_stamp,
        item_id,
        'fab' as game_id,
        pitch,
        cost,
        power,
        defense,
        life,
        intellect,
        classes,
        talents,
        card_types,
        subtypes
    from {{ ref('int_fab__cards') }}
)

{{ seen('observed', ['item_id'], ref('int_fab__days')) }}
