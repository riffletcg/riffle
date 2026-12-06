-- Each player a source names, with the keyed pseudonym the metagame's tables carry and the
-- handle no released table holds. A build made without the pseudonym key gives no player an
-- id, and keeps none here.
select player_id, source, handle, false as show_handle
from {{ ref('int_metagame__players') }}
where player_id is not null
