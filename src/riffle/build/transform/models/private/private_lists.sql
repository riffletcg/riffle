-- The owner's lists, one a file, named by the title the newest version gives or else by the
-- file's path. Each is a private deck of Magic's, at its newest version.
with versions as (
    select name, count(*) as current_version, arg_max(title, capture_stamp) as title
    from {{ ref('int_private__versions') }}
    group by name
)

select
    riffle_id('owner_list:' || name) as list_id,
    {{ owner_space() }} as space_id,
    'deck' as kind,
    'mtg' as game_id,
    cast(null as varchar) as format,
    coalesce(title, name) as name,
    cast(null as varchar) as folder_id,
    'private' as visibility,
    cast(null as varchar) as printing_rule,
    cast(current_version as integer) as current_version,
    name as path
from versions
