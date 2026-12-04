-- One TCGplayer product a row, for every capture of a group's product list.
select
    capture_stamp,
    capture_at,
    capture_feed,
    cast(productId as varchar) as tcgplayer_id,
    name,
    categoryId as category_id,
    groupId as group_id
from {{ source('tcgcsv', 'products__v1') }}
