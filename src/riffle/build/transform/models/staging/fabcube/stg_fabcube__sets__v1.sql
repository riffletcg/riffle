-- One edition of a set a row, with the day it came out, for every capture of a set file.
with editions as (
    select capture_stamp, capture_at, unique_id, id, name, unnest(coalesce(printings, [null])) as printing
    from {{ source('fabcube', 'sets__v1') }}
)

select
    capture_stamp,
    capture_at,
    unique_id as fabcube_set_id,
    id as set_code,
    name,
    printing.edition as edition_code,
    try_cast(nullif(printing.initial_release_date, '') as date) as released_at
from editions
