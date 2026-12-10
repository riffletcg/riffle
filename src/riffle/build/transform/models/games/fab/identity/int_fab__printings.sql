-- One printing a row for every capture of the card file, with its Riffle ids. The data set
-- lists a printing once for each foiling; Riffle's printing is one edition of a card id in
-- one art variation, and its foilings are its finishes. The same card id is printed in
-- Alpha, Unlimited, and First Edition, so the edition is part of what names it; the art is
-- named by the card id and art variation alone, so an edition reprinted with the same art
-- shares it.
with printed as (
    select
        card.capture_stamp,
        card.capture_at,
        card.language_code,
        card.fabcube_id,
        card.item_id,
        card.name,
        unnest(card.printings) as printing
    from {{ ref('int_fab__cards') }} as card
),

coded as (
    select
        printed.* exclude (printing),
        printing.unique_id as fabcube_printing_id,
        printing.id as printed_id,
        printing.set_id as set_code,
        printing.edition as edition_code,
        printing.foiling as foiling_code,
        printing.rarity as rarity_code,
        coalesce(printing.artists, []) as artists,
        list_sort(coalesce(printing.art_variations, [])) as art_variation_codes,
        nullif(printing.flavor_text_plain, '') as flavor_text,
        nullif(printing.image_url, '') as image_url,
        nullif(printing.tcgplayer_product_id, '') as tcgplayer_id
    from printed
),

coded_art as (
    select coded.capture_stamp, coded.fabcube_printing_id, unnest(coded.art_variation_codes) as code
    from coded
),

art as (
    select
        coded_art.capture_stamp,
        coded_art.fabcube_printing_id,
        list(vocabulary.value order by vocabulary.value) as art_variations,
        count(vocabulary.value) = count(*) as art_known
    from coded_art
    left join {{ ref('int_fab__vocabulary') }} as vocabulary
        on vocabulary.kind = 'art_variation' and vocabulary.code = coded_art.code
    group by all
),

valued as (
    select
        coded.*,
        edition.value as edition,
        foiling.value as finish,
        rarity.value as rarity,
        coalesce(art.art_variations, []) as art_variations,
        coalesce(art.art_known, true) as art_known
    from coded
    left join {{ ref('int_fab__vocabulary') }} as edition
        on edition.kind = 'edition' and edition.code = coded.edition_code
    left join {{ ref('int_fab__vocabulary') }} as foiling
        on foiling.kind = 'foiling' and foiling.code = coded.foiling_code
    left join {{ ref('int_fab__vocabulary') }} as rarity
        on rarity.kind = 'rarity' and rarity.code = coded.rarity_code
    left join art
        on art.capture_stamp = coded.capture_stamp and art.fabcube_printing_id = coded.fabcube_printing_id
),

seeded as (
    select
        *,
        case when len(art_variations) = 0 then 'none' else array_to_string(art_variations, '+') end
            as art_variation
    from valued
)

select
    case when edition is not null and art_known
            then printed_id || ':' || edition || ':' || art_variation
    end as product_seed,
    case when art_known then printed_id || ':' || art_variation end as illustration_seed,
    riffle_id('fab_printing:' || product_seed) as product_id,
    riffle_id('fab_illustration:' || illustration_seed) as illustration_id,
    riffle_id('fab_set:' || set_code) as set_id,
    *
from seeded
where printed_id is not null and set_code is not null
