-- Each set code with its set, for the sources that name a set by its code alone. A code
-- two sets have carried is the set seen last.
select code, set_id
from {{ ref('mtg__sets') }}
qualify row_number() over (partition by code order by last_seen desc, set_id asc) = 1
