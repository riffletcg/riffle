-- The stamp of every capture of Scryfall's bulk file of printings, the feed Magic's rows
-- are created from.
select distinct capture_stamp
from {{ ref('stg_scryfall__cards__v1') }}
