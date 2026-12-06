-- One unit a row, as its card prints it, for every capture of the units file.
select
    capture_stamp,
    capture_at,
    title,
    subtitle,
    faction,
    rank,
    coalesce("unique", false) as is_unique,
    miniatures,
    coalesce(keywords, []) as keywords,
    coalesce(upgrade_bar, []) as upgrade_bar,
    stats,
    coalesce(weapons, []) as weapons
from {{ source('legion', 'units__v1') }}
