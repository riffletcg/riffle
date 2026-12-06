-- The official formats, as their definitions in curation give them. A format whose banned
-- and restricted lists are the catalog's has each item's status from the source its game's
-- rows are created from.
select
    formats.game_id,
    formats.format,
    formats.name,
    formats.kind,
    formats.markets,
    formats.definition_version,
    case when formats.from_catalog then coalesce(games.creating_source, 'curation') else 'curation' end
        as legality_source,
    cast(null as varchar) as edition_id,
    {{ as_of() }} as updated_at
from {{ source('curation', 'formats') }} as formats
left join {{ source('curation', 'games') }} as games on games.game_id = formats.game_id
