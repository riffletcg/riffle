-- Each item with every item-level field the search language asks about, named as the core's
-- search names its columns, so a device reads a row as it is. A legality is keyed by the
-- format, or by the format and the market where it holds in one market only. Two statuses
-- of one key, which the hold gates report, give the first in order, so the table still builds.
with keyed as (
    select
        item_id,
        case market when 'all' then format else format || '@' || market end as key,
        min(status) as status
    from {{ ref('legalities') }}
    group by all
),

legalities as (
    select item_id, map_from_entries(list({'key': key, 'value': status} order by key)) as legalities
    from keyed
    group by item_id
),

tags as (
    select item_id, list(distinct tag order by tag) as tags
    from {{ ref('item_tags') }}
    group by item_id
)

select
    items.item_id,
    items.game_id,
    items.component,
    items.collectible,
    items.name,
    cards.rules_text as text,
    cards.type_line as type,
    magic.mana_value as cost,
    magic.mana_cost,
    magic.mana_value,
    list_transform(magic.colors, lambda colour: lower(colour)) as colors,  -- noqa: RF02
    list_transform(magic.color_identity, lambda colour: lower(colour)) as color_identity,  -- noqa: RF02
    try_cast(json_extract_string(cards.extra, '$.power') as double) as power,
    try_cast(json_extract_string(cards.extra, '$.toughness') as double) as toughness,
    try_cast(json_extract_string(cards.extra, '$.loyalty') as double) as loyalty,
    units.faction,
    fab.pitch,
    fab.classes,
    fab.talents,
    coalesce(legalities.legalities, cast(map() as map(varchar, varchar))) as legalities,  -- noqa: LT01
    coalesce(tags.tags, []) as tags,
    items.updated_at
from {{ ref('items') }} as items
left join {{ ref('cards') }} as cards on cards.item_id = items.item_id
left join {{ ref('mtg_cards') }} as magic on magic.item_id = items.item_id
left join {{ ref('units') }} as units on units.item_id = items.item_id
left join {{ ref('fab_cards') }} as fab on fab.item_id = items.item_id
left join legalities on legalities.item_id = items.item_id
left join tags on tags.item_id = items.item_id
where items.merged_into is null and items.retired_at is null
