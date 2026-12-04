-- Magic's own columns for a card. A card with two sides and no cost or colors of its own
-- has its front's, which are the card's everywhere but on the battlefield.
with observed as (
    select
        capture_stamp,
        item_id,
        'mtg' as game_id,
        coalesce(mana_cost, faces[1].mana_cost) as mana_cost,
        mana_value,
        {{ wubrg('coalesce(colors, faces[1].colors)') }} as colors,
        {{ wubrg('color_identity') }} as color_identity,
        coalesce(keywords, []) as keywords,
        layout
    from {{ ref('int_mtg__cards') }}
)

{{ seen('observed', ['item_id'], ref('int_mtg__days')) }}
