-- The lines of each deck list, each resolved to the catalog's item through the core's list
-- reader where its name names one card. Magic Online's lists name no printing.
select
    entries.list_id,
    entries.section,
    entries.line,
    entries.name,
    entries.qty,
    names.item_id,
    cast(null as varchar) as product_id,
    cast(null as varchar[]) as options,
    'mtg' as game_id,
    lists.capture_stamp as updated_at
from {{ ref('int_metagame__entries') }} as entries
inner join {{ ref('int_metagame__lists') }} as lists on lists.list_id = entries.list_id
left join {{ ref('int_metagame__names') }} as names on names.name = entries.name
