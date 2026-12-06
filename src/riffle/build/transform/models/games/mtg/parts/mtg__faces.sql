-- Each side of a Magic card, the front numbered 0. A card with one side has that one.
with sides as (
    select
        card.capture_stamp,
        card.item_id,
        cast({{ face_numbers('card.faces') }} as smallint) as face,
        {{ faces_of('card.faces') }} as side,
        card.* exclude (capture_stamp, item_id, faces)
    from {{ ref('int_mtg__cards') }} as card
),

observed as (
    select
        capture_stamp,
        item_id,
        face,
        'mtg' as game_id,
        coalesce(side.name, name) as name,
        coalesce(side.type_line, type_line) as type_line,
        coalesce(side.oracle_text, oracle_text) as rules_text,
        coalesce(side.mana_cost, mana_cost) as cost,
        cast(null as varchar) as spoken_text,
        {{ compact("""{
            'colors': """ ~ wubrg('coalesce(side.colors, colors)') ~ """,
            'color_indicator': """ ~ wubrg('coalesce(side.color_indicator, color_indicator)') ~ """,
            'power': coalesce(side.power, power),
            'toughness': coalesce(side.toughness, toughness),
            'loyalty': coalesce(side.loyalty, loyalty),
            'defense': coalesce(side.defense, defense)
        }""") }} as extra
    from sides
)

{{ seen('observed', ['item_id', 'face'], ref('int_mtg__days')) }}
