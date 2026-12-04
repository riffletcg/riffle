-- One TCGplayer market price a row, for every capture of a group's price list. A product
-- has a row for each printing it is sold in, which the list names as its subtype.
select
    capture_stamp,
    capture_feed,
    capture_sha256,
    cast(productId as varchar) as tcgplayer_id,
    case when lower(subTypeName) like '%foil%' then 'foil' else 'nonfoil' end as finish,
    marketPrice as price
from {{ source('tcgcsv', 'prices__v1') }}
