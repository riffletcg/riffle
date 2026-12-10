-- How many of an archetype's lists play each card in each section, the copies they play in all,
-- and the mean a list that plays it plays, in a format over each span of days: the counts by
-- copies, added up. Every row is one source's.
select
    game_id,
    source,
    format,
    days,
    since,
    until,
    archetype,
    section,
    name,
    item_id,
    cast(sum(lists) as integer) as lists,
    cast(sum(copies * lists) as integer) as copies,
    sum(copies * lists) / sum(lists) as mean_copies,
    max(updated_at) as updated_at
from {{ ref('archetype_card_copies') }}
group by game_id, source, format, days, since, until, archetype, section, name, item_id
