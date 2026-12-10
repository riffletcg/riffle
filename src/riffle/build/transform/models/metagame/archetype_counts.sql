-- Each archetype's lists and players in a format over each span of days, and its best finish:
-- the best place, then the most wins, then the newest event. A league's lists have no place,
-- so they come after every placed list. Every row is one source's.
with listed as (
    select
        spans.game_id,
        spans.source,
        spans.format,
        spans.days,
        spans.since,
        spans.until,
        archetypes.archetype,
        lists.list_id,
        lists.player_id,
        lists.rank,
        lists.wins,
        lists.updated_at,
        row_number() over (
            partition by spans.game_id, spans.source, spans.format, spans.days, archetypes.archetype
            order by lists.rank asc nulls last, lists.wins desc nulls last, spans.date desc, lists.list_id asc
        ) as place
    from {{ ref('int_metagame__spans') }} as spans
    inner join {{ ref('lists') }} as lists on lists.event_id = spans.event_id
    inner join {{ ref('archetypes') }} as archetypes on archetypes.list_id = lists.list_id
)

select
    game_id,
    source,
    format,
    days,
    since,
    until,
    archetype,
    cast(count(*) as integer) as lists,
    cast(count(distinct player_id) as integer) as players,
    max(list_id) filter (where place = 1) as best_list_id,
    max(rank) filter (where place = 1) as best_rank,
    max(wins) filter (where place = 1) as best_wins,
    max(updated_at) as updated_at
from listed
group by game_id, source, format, days, since, until, archetype
