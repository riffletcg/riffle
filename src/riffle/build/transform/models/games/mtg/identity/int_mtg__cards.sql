-- One card a row for every capture that held a printing of it. A card's own fields are the
-- same on every printing, so one printing speaks for the card: the one with the lowest
-- Scryfall id. A reversible printing carries the card's fields on its faces, both copies
-- of one card, so another printing speaks for the card when there is one, and the first
-- face does when there is none.
with chosen as (
    select *
    from {{ ref('int_mtg__printings') }}
    qualify row_number() over (partition by capture_stamp, item_id order by reversible, scryfall_id) = 1
),

read as (
    select
        capture_stamp,
        capture_at,
        item_id,
        scryfall_id,
        scryfall_oracle_id,
        layout,
        parts,
        color_identity,
        keywords,
        game_changer,
        case when reversible then null else faces end as faces,
        case when reversible then faces[1].name else name end as name,
        case when reversible then faces[1].type_line else type_line end as type_line,
        case when reversible then faces[1].oracle_text else oracle_text end as oracle_text,
        case when reversible then faces[1].mana_cost else mana_cost end as mana_cost,
        case when reversible then faces[1].colors else colors end as colors,
        case when reversible then faces[1].color_indicator else color_indicator end as color_indicator,
        case when reversible then faces[1].power else power end as power,
        case when reversible then faces[1].toughness else toughness end as toughness,
        case when reversible then faces[1].loyalty else loyalty end as loyalty,
        case when reversible then faces[1].defense else defense end as defense,
        mana_value,
        produced_mana,
        hand_modifier,
        life_modifier
    from chosen
)

select
    *,
    case
        when layout in ('token', 'double_faced_token') then 'token'
        when layout = 'emblem' then 'emblem'
        else 'card'
    end as component,
    -- What a list is built from: not a token, an emblem, an art card, or the two halves of
    -- a meld joined, which is no card of its own.
    layout not in ('token', 'double_faced_token', 'emblem', 'art_series')
    and len(list_filter(parts, lambda part: part.id = scryfall_id and part.component = 'meld_result')) = 0
        as collectible
from read
