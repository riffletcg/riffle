-- One Card Kingdom price a row, for every capture of its price list: what it sells an item
-- for in each condition it grades, and what it pays for one near mint. An item is a printing
-- by its Scryfall id, in the finish its row names.
with items as (
    select
        capture_stamp,
        capture_feed,
        capture_sha256,
        sku,
        scryfall_id,
        case
            when variation ilike '%etched%' then 'etched'
            when lower(is_foil) = 'true' then 'foil'
            else 'nonfoil'
        end as finish,
        price_retail,
        qty_retail,
        price_buy,
        qty_buying,
        condition_values as graded
    from {{ source('cardkingdom', 'pricelist__v1') }}
)

select
    capture_stamp,
    capture_feed,
    capture_sha256,
    sku,
    scryfall_id,
    finish,
    unnest(
        [
            {
                'kind': 'sell',
                'condition': 'NM',
                'price': coalesce(graded.nm_price, price_retail),
                'qty': coalesce(graded.nm_qty, qty_retail)
            },
            {'kind': 'sell', 'condition': 'EX', 'price': graded.ex_price, 'qty': graded.ex_qty},
            {'kind': 'sell', 'condition': 'VG', 'price': graded.vg_price, 'qty': graded.vg_qty},
            {'kind': 'sell', 'condition': 'G', 'price': graded.g_price, 'qty': graded.g_qty},
            {'kind': 'buy', 'condition': 'NM', 'price': price_buy, 'qty': qty_buying}
        ],
        recursive := true
    )
from items
