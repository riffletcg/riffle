-- Each side of a card in each language it was printed in, as MTGJSON gives the printed
-- translations. Many printings carry one translation; the printing with the lowest
-- MTGJSON id speaks for the card.
with printed as (
    select distinct scryfall_id, item_id
    from {{ ref('int_mtg__printings') }}
),

held as (
    select
        card.capture_stamp,
        printed.item_id,
        cast(card.face as smallint) as face,
        card.mtgjson_uuid,
        unnest(card.translations) as translation
    from {{ ref('int_mtg__mtgjson_cards') }} as card
    inner join printed on printed.scryfall_id = card.scryfall_id
),

observed as (
    select
        capture_stamp,
        item_id,
        face,
        {{ language('mtgjson', 'translation.language') }} as lang,
        'mtgjson' as source,
        'mtg' as game_id,
        arg_min(coalesce(translation.faceName, translation.name), mtgjson_uuid) as name,
        arg_min(translation.type, mtgjson_uuid) as type_line,
        arg_min(translation.text, mtgjson_uuid) as rules_text,
        true as official,
        cast(null as varchar) as translator,
        cast(null as varchar) as spoken_text
    from held
    where coalesce(translation.faceName, translation.name) is not null
    group by all
)

{{ seen('observed', ['item_id', 'face', 'lang', 'source'], ref('int_mtg__mtgjson_days')) }}
