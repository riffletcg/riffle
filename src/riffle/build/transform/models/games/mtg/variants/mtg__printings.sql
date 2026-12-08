-- What makes one printing of a Magic card distinct: its set and number, its language, its
-- rarity, the finishes it comes in, its art, and its frame.
with observed as (
    select
        printing.capture_stamp,
        printing.product_id,
        'mtg' as game_id,
        printing.item_id,
        printing.set_id,
        printing.collector_number,
        {{ language('scryfall', 'printing.lang') }} as lang,
        printing.rarity,
        printing.finishes,
        {{ mtg_id(
            'scryfall_illustration', 'coalesce(printing.faces[1].illustration_id, printing.scryfall_illustration_id)'
        ) }} as illustration_id,
        printing.frame,
        printing.image_url,
        {{ compact("""{
            'promo_types': printing.promo_types,
            'frame_effects': printing.frame_effects,
            'watermark': printing.watermark,
            'full_art': printing.full_art,
            'textless': printing.textless,
            'oversized': printing.oversized,
            'booster': printing.booster,
            'reprint': printing.reprint,
            'variation': printing.variation,
            'content_warning': printing.content_warning,
            'games': printing.games,
            'multiverse_ids': printing.multiverse_ids,
            'mtgo_id': printing.mtgo_id,
            'mtgo_foil_id': printing.mtgo_foil_id,
            'arena_id': printing.arena_id,
            'tcgplayer_id': printing.tcgplayer_id,
            'tcgplayer_etched_id': printing.tcgplayer_etched_id,
            'cardmarket_id': printing.cardmarket_id
        }""") }} as extra
    from {{ ref('int_mtg__printings') }} as printing
)

{{ seen('observed', ['product_id'], ref('int_mtg__days')) }}
