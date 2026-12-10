-- Each player a source names, with the keyed pseudonym the metagame's tables carry and the
-- handle no public table holds. A handle may be shown only where its source's curation says
-- the source publishes self-chosen names whose showing its terms allow. A build made without
-- the pseudonym key gives no player an id, and keeps none here.
select players.player_id, players.source, players.handle, coalesce(sources.show_handle, false) as show_handle
from {{ ref('int_metagame__players') }} as players
left join {{ source('curation', 'sources') }} as sources on sources.source = players.source
where players.player_id is not null
