-- Each piece of art, by Scryfall's id for it, with who made it and the first printing to
-- carry it: the one released first, and of those the one with the lowest Scryfall id.
with sides as (
    select
        capture_stamp,
        product_id,
        scryfall_id,
        released_at,
        {{ faces_of('faces') }} as face,
        scryfall_illustration_id,
        artist
    from {{ ref('int_mtg__printings') }}
),

carried as (
    select
        capture_stamp,
        product_id,
        scryfall_id,
        released_at,
        coalesce(face.illustration_id, scryfall_illustration_id) as scryfall_illustration_id,
        coalesce(face.artist, artist) as artist
    from sides
),

observed as (
    select
        capture_stamp,
        {{ mtg_id('scryfall_illustration', 'scryfall_illustration_id') }} as illustration_id,
        'mtg' as game_id,
        coalesce(
            list_sort(list_distinct(flatten(list(string_split(artist, ' & ')) filter (where artist is not null)))), []
        ) as artists,
        arg_min(product_id, (coalesce(released_at, date '9999-12-31'), scryfall_id)) as first_product_id
    from carried
    where scryfall_illustration_id is not null
    group by all
)

{{ seen('observed', ['illustration_id'], ref('int_mtg__days')) }}
