-- How each card does in the games people shared, a format and a month at a time: its win
-- rate in the games it was seen in, opening hand or drawn, with the Wilson interval; in the
-- games it started in hand; and the rate's improvement over the games it was in the deck and
-- never seen. Every cell counts its distinct contributors and the largest share one of them
-- holds, so a release publishes only the cells enough people make up.
with decked as (
    select
        games.game_id,
        games.format,
        strftime(games.played_on, '%Y-%m') as period,
        games.contributor,
        games.won,
        card.item_id,
        list_contains(games.seen, card.item_id) as seen,
        list_contains(games.opening, card.item_id) as opening,
        games.capture_stamp
    from {{ ref('int_metagame__shared_games') }} as games,
        unnest(games.deck) as card (item_id)
),

contributed as (
    select game_id, format, period, item_id, max(games) as most
    from (
        select game_id, format, period, item_id, contributor, count(*) as games
        from decked
        where seen
        group by all
    )
    group by all
),

cells as (
    select
        game_id,
        format,
        period,
        item_id,
        cast(count(*) filter (where seen) as integer) as games,
        cast(count(*) filter (where seen and won) as double) as wins,
        cast(count(*) filter (where opening) as double) as opened,
        cast(count(*) filter (where opening and won) as double) as opened_won,
        cast(count(*) filter (where not seen) as double) as unseen,
        cast(count(*) filter (where not seen and won) as double) as unseen_won,
        cast(count(distinct contributor) filter (where seen) as integer) as contributors,
        max(capture_stamp) as updated_at
    from decked
    group by all
)

select
    'format' as scope,
    cells.format as scope_id,
    cells.period,
    cells.item_id,
    'all' as colour_pair,
    'all' as skill_band,
    cells.games,
    cells.wins / cells.games as gih_wr,
    case when cells.opened > 0 then cells.opened_won / cells.opened end as oh_wr,
    case when cells.unseen > 0 then cells.wins / cells.games - cells.unseen_won / cells.unseen end as iwd,
    cast(null as double) as avg_pick,
    {{ wilson_low('cells.wins', 'cells.games') }} as interval_low,
    {{ wilson_high('cells.wins', 'cells.games') }} as interval_high,
    'games-in-hand' as method,
    '1' as method_version,
    'consented' as basis,
    cells.contributors,
    contributed.most / cells.games as top_share,
    cells.game_id,
    cells.updated_at
from cells
inner join contributed using (game_id, format, period, item_id)  -- noqa: ST07
where cells.games > 0
