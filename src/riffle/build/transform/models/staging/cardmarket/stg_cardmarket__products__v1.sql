-- One Cardmarket product a row, for every capture of a product list.
select
    capture_stamp,
    capture_at,
    capture_feed,
    cast(idProduct as varchar) as cardmarket_id,
    name,
    idCategory as category_id,
    idExpansion as expansion_id
from {{ source('cardmarket', 'products__v1') }}
