-- The stamp of every capture of the data set's card file, the feed Flesh and Blood's rows
-- are created from.
select distinct capture_stamp
from {{ ref('stg_fabcube__cards__v1') }}
