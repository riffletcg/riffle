-- The stamp of every capture of MTGJSON's file of every printing.
select distinct capture_stamp
from {{ ref('stg_mtgjson__sets__v1') }}
