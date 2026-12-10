-- Magic's own columns for a printing. A printing is playable when some format allows it:
-- Scryfall marks a printing no tournament allows as not legal everywhere.
with observed as (
    select
        capture_stamp,
        product_id,
        'mtg' as game_id,
        promo,
        digital,
        border_color as border,
        frame,
        security_stamp,
        len(list_filter(map_values(legalities), lambda status: status <> 'not_legal')) > 0 as playable
    from {{ ref('int_mtg__printings') }}
)

{{ seen('observed', ['product_id'], ref('int_mtg__days')) }}
