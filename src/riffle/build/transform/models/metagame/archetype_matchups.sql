-- How each archetype's matches went against each archetype in a format over each span of days,
-- counted from its own side. A match between two archetypes counts once for each; a mirror
-- match counts once, under the archetype against itself, a decided one as a win. A match counts
-- where both its lists have an archetype. Every row is one source's, and a source whose
-- curation says its results may not be made into win rates gives no row.
with played as (
    select
        spans.game_id,
        spans.source,
        spans.format,
        spans.days,
        spans.since,
        spans.until,
        on_a.archetype as archetype_a,
        on_b.archetype as archetype_b,
        matches.result,
        matches.updated_at
    from {{ ref('int_metagame__spans') }} as spans
    inner join {{ source('curation', 'sources') }} as sources
        on sources.source = spans.source and sources.win_rates
    inner join {{ ref('matches') }} as matches on matches.event_id = spans.event_id
    inner join {{ ref('archetypes') }} as on_a on on_a.list_id = matches.list_a
    inner join {{ ref('archetypes') }} as on_b on on_b.list_id = matches.list_b
),

sides as (
    select
        * exclude (archetype_a, archetype_b, result),
        archetype_a as archetype,
        archetype_b as opponent,
        case
            when result = 'draw' then 'draw'
            when result = 'a' or archetype_a = archetype_b then 'win'
            else 'loss'
        end as outcome
    from played
    union all
    select
        * exclude (archetype_a, archetype_b, result),
        archetype_b as archetype,
        archetype_a as opponent,
        case result when 'draw' then 'draw' when 'b' then 'win' else 'loss' end as outcome
    from played
    where archetype_a <> archetype_b
)

select
    game_id,
    source,
    format,
    days,
    since,
    until,
    archetype,
    opponent,
    cast(count(*) filter (where outcome = 'win') as integer) as wins,
    cast(count(*) filter (where outcome = 'loss') as integer) as losses,
    cast(count(*) filter (where outcome = 'draw') as integer) as draws,
    max(updated_at) as updated_at
from sides
group by game_id, source, format, days, since, until, archetype, opponent
