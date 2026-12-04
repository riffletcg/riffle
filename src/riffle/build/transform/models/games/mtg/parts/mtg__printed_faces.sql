-- Each side of a printing as it is printed, in the printing's language: its name, type
-- line, and text where they differ from the card's own, its flavor text, and its art.
with sides as (
    select
        printing.capture_stamp,
        printing.product_id,
        cast({{ face_numbers('printing.faces') }} as smallint) as face,
        {{ faces_of('printing.faces') }} as side,
        printing.printed_name,
        printing.printed_type_line,
        printing.printed_text,
        printing.flavor_text,
        printing.scryfall_illustration_id,
        printing.artist
    from {{ ref('int_mtg__printings') }} as printing
),

observed as (
    select
        capture_stamp,
        product_id,
        face,
        'mtg' as game_id,
        coalesce(side.printed_name, printed_name) as printed_name,
        coalesce(side.printed_type_line, printed_type_line) as printed_type_line,
        coalesce(side.printed_text, printed_text) as printed_text,
        coalesce(side.flavor_text, flavor_text) as flavor_text,
        {{ mtg_id('scryfall_illustration', 'coalesce(side.illustration_id, scryfall_illustration_id)') }}
            as illustration_id,
        coalesce(side.artist, artist) as artist,
        cast(null as varchar) as spoken_text
    from sides
)

{{ seen('observed', ['product_id', 'face'], ref('int_mtg__days')) }}
