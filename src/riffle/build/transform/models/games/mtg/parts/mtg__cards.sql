-- A Magic card as a card: its type line and its rules text. A card with several sides and
-- no text of its own has its sides' texts, one to a line.
with observed as (
    select
        capture_stamp,
        item_id,
        'mtg' as game_id,
        type_line,
        coalesce(
            oracle_text,
            nullif(array_to_string(
                list_filter(
                    list_transform(coalesce(faces, []), lambda face: face.oracle_text),
                    lambda held: held is not null and held <> ''
                ),
                chr(10)
            ), '')
        ) as rules_text,
        cast(null as varchar) as spoken_text,
        {{ compact("""{
            'power': power,
            'toughness': toughness,
            'loyalty': loyalty,
            'defense': defense,
            'hand_modifier': hand_modifier,
            'life_modifier': life_modifier,
            'color_indicator': """ ~ wubrg('color_indicator') ~ """,
            'produced_mana': produced_mana,
            'game_changer': game_changer
        }""") }} as extra
    from {{ ref('int_mtg__cards') }}
)

{{ seen('observed', ['item_id'], ref('int_mtg__days')) }}
