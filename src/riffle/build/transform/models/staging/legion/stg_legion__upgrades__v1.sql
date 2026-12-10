-- One upgrade card a row, for every capture of the upgrades file. An upgrade restricted to
-- no unit may be taken by any unit with a slot of its type.
select
    capture_stamp,
    capture_at,
    name,
    type as upgrade_type,
    coalesce("unique", false) as is_unique,
    coalesce(adds_miniature, false) as adds_miniature,
    coalesce(restricted_to, []) as restricted_to,
    coalesce(keywords, []) as keywords,
    coalesce(weapons, []) as weapons
from {{ source('legion', 'upgrades__v1') }}
