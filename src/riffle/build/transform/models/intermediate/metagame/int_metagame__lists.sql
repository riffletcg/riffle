-- One deck list a row, from the newest capture of each event's page that held lists: who
-- played it by the handle the source shows, where they finished, and the cards of each
-- section. A league shows only lists that won all five of their matches, and says so by
-- giving no record.
with events as (
    select *
    from {{ ref('stg_mtgo__events__v1') }}
    qualify capture_stamp = max(capture_stamp) over (partition by slug)
),

lists as (
    select
        events.capture_stamp,
        events.capture_sha256,
        events.slug,
        events.kind,
        events.standings,
        unnest(events.decklists) as list
    from events
)

select
    'mtgo' as source,
    capture_stamp,
    capture_sha256,
    riffle_id('mtgo_event:' || slug) as event_id,
    riffle_id('mtgo_list:' || slug || '/' || coalesce(list.loginid, list.player)) as list_id,
    coalesce(list.player, list.loginid) as handle,
    -- A standing names its player by the source's id where it has one, else by the handle.
    list_min(
        list_transform(
            list_filter(
                standings,
                lambda standing: lower(standing.loginid) = lower(list.loginid)
                    or lower(standing.login_name) = lower(list.player)
            ),
            lambda standing: standing.rank
        )
    ) as rank,
    coalesce(try_cast(list.wins.wins as smallint), case when kind = 'league' then 5 end) as wins,
    coalesce(try_cast(list.wins.losses as smallint), case when kind = 'league' then 0 end) as losses,
    list.main_deck,
    list.sideboard_deck
from lists
