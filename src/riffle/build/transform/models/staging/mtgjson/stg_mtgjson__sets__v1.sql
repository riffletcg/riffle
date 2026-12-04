-- One set a row, as MTGJSON gives it, for every capture of its file of every printing.
select
    capture_stamp,
    capture_at,
    code as set_code,
    name as set_name,
    coalesce(cards, []) as cards,
    coalesce(sealedProduct, []) as sealed_products,
    booster as boosters
from {{ source('mtgjson', 'sets__v1') }}
