-- The deck lists of each event, with where each finished. A player is named only by a keyed
-- pseudonym, never by the handle the source shows.
select
    lists.list_id,
    lists.event_id,
    'deck' as kind,
    players.player_id,
    cast(lists.rank as integer) as rank,
    cast(lists.wins as smallint) as wins,
    cast(lists.losses as smallint) as losses,
    cast(null as smallint) as draws,
    'mtg' as game_id,
    lists.capture_stamp as updated_at
from {{ ref('int_metagame__lists') }} as lists
left join {{ ref('int_metagame__players') }} as players
    on players.source = lists.source and players.handle = lists.handle
