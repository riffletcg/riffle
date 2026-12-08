-- Each source that names players: whether its players' handles may be shown, the address
-- of a player's profile page on it, with {handle} where the handle goes, which the service
-- reads once to check that a person who claims a handle can edit its page (empty where the
-- source has no such page), and the source's own name and games, which a person picking the
-- source reads.
select
    named.source,
    coalesce(sources.show_handle, false) as show_handle,
    coalesce(sources.profile_url, '') as profile_url,
    coalesce(sources.title, named.source) as title,
    coalesce(sources.games, []::varchar[]) as games
from (select distinct source from {{ ref('int_metagame__players') }}) as named
left join {{ source('curation', 'sources') }} as sources on sources.source = named.source
