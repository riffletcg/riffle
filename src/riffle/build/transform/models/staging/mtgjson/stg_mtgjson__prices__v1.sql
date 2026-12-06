-- One price a row from MTGJSON's price files, for every capture of them: a vendor's price
-- of a printing on one day, in one finish, as a sale or a purchase. The vendor's own days
-- are kept as MTGJSON names them, and its finish "normal" is a printing without foil.
with markets as (
    select capture_stamp, capture_feed, capture_sha256, key as mtgjson_uuid, 'paper' as market,
        unnest(map_entries(paper)) as vendor
    from {{ source('mtgjson', 'prices__v1') }}
    union all
    select capture_stamp, capture_feed, capture_sha256, key as mtgjson_uuid, 'mtgo' as market,
        unnest(map_entries(mtgo)) as vendor
    from {{ source('mtgjson', 'prices__v1') }}
),

kinds as (
    select
        capture_stamp, capture_feed, capture_sha256, mtgjson_uuid, market,
        vendor.key as vendor,
        vendor.value.currency as currency,
        unnest([{'kind': 'sell', 'held': vendor.value.retail}, {'kind': 'buy', 'held': vendor.value.buylist}])
            as kind
    from markets
),

finishes as (
    select
        capture_stamp, capture_feed, capture_sha256, mtgjson_uuid, market, vendor, currency,
        kind.kind as kind,
        unnest(map_entries(kind.held)) as finish
    from kinds
),

days as (
    select
        capture_stamp, capture_feed, capture_sha256, mtgjson_uuid, market, vendor, currency, kind,
        case finish.key when 'normal' then 'nonfoil' else finish.key end as finish,
        unnest(map_entries(finish.value)) as day
    from finishes
)

select
    capture_stamp,
    capture_feed,
    capture_sha256,
    mtgjson_uuid,
    market,
    vendor,
    currency,
    kind,
    finish,
    cast(day.key as date) as day,
    day.value as price
from days
