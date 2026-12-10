-- Each line of each deck list with what the catalog says of its card that a deck's page shows:
-- the type line of its front face, its cost as its game writes it, and that cost as a number,
-- which a deck's curve counts. A line whose name resolved to no card has none of them.
select
    entries.list_id,
    entries.section,
    entries.line,
    entries.name,
    entries.qty,
    entries.item_id,
    faces.type_line,
    coalesce(magic.mana_cost, faces.cost) as cost,
    coalesce(magic.mana_value, try_cast(faces.cost as double)) as cost_value,
    entries.game_id,
    greatest(entries.updated_at, faces.updated_at, magic.updated_at) as updated_at
from {{ ref('entries') }} as entries
left join {{ ref('faces') }} as faces on faces.item_id = entries.item_id and faces.face = 0
left join {{ ref('mtg_cards') }} as magic on magic.item_id = entries.item_id
