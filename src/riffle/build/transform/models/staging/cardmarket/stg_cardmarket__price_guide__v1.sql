-- One Cardmarket trend price a row, for every capture of a game's price guide: a product's
-- price as printed without a foil finish, and as printed with one.
select
    capture_stamp,
    capture_feed,
    capture_sha256,
    cast(idProduct as varchar) as cardmarket_id,
    unnest(
        [{'finish': 'nonfoil', 'price': trend}, {'finish': 'foil', 'price': "trend-foil"}], recursive := true
    )
from {{ source('cardmarket', 'price_guide__v1') }}
