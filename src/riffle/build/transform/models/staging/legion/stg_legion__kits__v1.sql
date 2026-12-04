-- One unit a kit builds a row, with the kit, for every capture of the kits file.
with kits as (
    select capture_stamp, capture_at, code, name, released_at, unnest(coalesce(units, [null])) as unit
    from {{ source('legion', 'kits__v1') }}
)

select
    capture_stamp,
    capture_at,
    code,
    name,
    released_at,
    unit.title as unit_title,
    unit.subtitle as unit_subtitle,
    unit.miniatures
from kits
