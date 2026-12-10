-- One event a row, for every capture of its page that held deck lists. The page's address
-- names the event, its day, and its number; the kind of event is a word of its name, and its
-- format the first.
with named as (
    select
        capture_stamp,
        capture_sha256,
        slug,
        description,
        decklists,
        standings,
        regexp_extract(slug, '^(.+?)-(\d{4}-\d{2}-\d{2})(\d+)$', ['name', 'day', 'number']) as parts
    from {{ source('mtgo', 'events__v1') }}
)

select
    capture_stamp,
    capture_sha256,
    slug,
    coalesce(description, parts.name) as name,
    split_part(parts.name, '-', 1) as format,
    case
        when parts.name like '%league%' then 'league'
        when parts.name like '%challenge%' then 'challenge'
        when parts.name like '%preliminary%' then 'preliminary'
        when parts.name like '%showcase%' then 'showcase'
        when parts.name like '%qualifier%' then 'qualifier'
        else 'tournament'
    end as kind,
    try_cast(parts.day as date) as day,
    decklists,
    standings
from named
where len(decklists) > 0
