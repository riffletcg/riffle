-- The lines of each version of the owner's lists, with the card the core's list reader
-- resolved each to; a line it could not resolve has no item.
select
    riffle_id('owner_list:' || lines.name) as list_id,
    versions.version,
    lines.line,
    lines.section as section_id,
    cast([] as varchar[]) as also_in,
    lines.item_id,
    cast(null as varchar) as custom_item_id,
    lines.product_id,
    lines.qty,
    lines.options,
    lines.tags as user_tags
from {{ ref('int_private__lines') }} as lines
inner join {{ ref('int_private__versions') }} as versions
    on versions.name = lines.name and versions.capture_stamp = lines.capture_stamp
