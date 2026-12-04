-- Each version of each of the owner's lists; each follows the one before it.
select
    riffle_id('owner_list:' || name) as list_id,
    version,
    capture_stamp as created_at,
    cast(null as varchar) as note,
    case when version > 1 then version - 1 end as parent_version
from {{ ref('int_private__versions') }}
