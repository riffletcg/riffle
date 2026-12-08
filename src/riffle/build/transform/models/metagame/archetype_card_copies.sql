-- How many of an archetype's lists play each card in each section, by how many copies they play,
-- in a format over each span of days. A card is the catalog's item, by the catalog's name, where
-- the list's name resolved to one, and the name the list gives where it did not; a list's lines
-- that name one card are added up. Every row is one source's.
with played as (
    select
        spans.game_id,
        spans.source,
        spans.format,
        spans.days,
        spans.since,
        spans.until,
        archetypes.archetype,
        entries.list_id,
        entries.section,
        entries.item_id,
        coalesce(items.name, entries.name) as name,
        sum(entries.qty) as copies,
        max(entries.updated_at) as updated_at
    from {{ ref('int_metagame__spans') }} as spans
    inner join {{ ref('archetypes') }} as archetypes on archetypes.event_id = spans.event_id
    inner join {{ ref('entries') }} as entries on entries.list_id = archetypes.list_id
    left join {{ ref('items') }} as items on items.item_id = entries.item_id
    group by all
)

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
    cast(copies as integer) as copies,
    cast(count(*) as integer) as lists,
    max(updated_at) as updated_at
from played
group by game_id, source, format, days, since, until, archetype, section, name, item_id, copies
