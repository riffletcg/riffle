-- One ruling on a card a row, for every capture of the bulk file of rulings.
select
    capture_stamp,
    capture_at,
    oracle_id as scryfall_oracle_id,
    source,
    published_at,
    comment as ruling
from {{ source('scryfall', 'rulings__v1') }}
