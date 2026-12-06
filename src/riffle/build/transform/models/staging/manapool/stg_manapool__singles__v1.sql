-- One Mana Pool price a row, for every capture of its list of singles: the lowest near mint
-- price of a printing in each finish. The list gives cents; a price here is in dollars.
with finishes as (
    select
        capture_stamp,
        capture_feed,
        capture_sha256,
        scryfall_id,
        unnest(
            [
                {'finish': 'nonfoil', 'cents': price_cents_nm},
                {'finish': 'foil', 'cents': price_cents_nm_foil},
                {'finish': 'etched', 'cents': price_cents_nm_etched}
            ],
            recursive := true
        )
    from {{ source('manapool', 'singles__v1') }}
)

select
    capture_stamp,
    capture_feed,
    capture_sha256,
    scryfall_id,
    finish,
    cast(cast(cents as decimal(18, 0)) / 100 as varchar) as price
from finishes
