-- The sections each version of the owner's lists has, as the core's list reader names them.
-- Every section counts toward the list's size but the maybeboard.
select distinct
    riffle_id('owner_list:' || lines.name) as list_id,
    versions.version,
    lines.section as section_id,
    cast(null as varchar) as parent_id,
    lines.section as name,
    lines.section <> 'maybeboard' as counts,
    cast(null as integer) as target_count,
    cast(null as varchar) as tag_rule,
    cast(null as varchar) as visibility
from {{ ref('int_private__lines') }} as lines
inner join {{ ref('int_private__versions') }} as versions
    on versions.name = lines.name and versions.capture_stamp = lines.capture_stamp
