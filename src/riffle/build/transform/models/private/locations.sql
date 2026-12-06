-- Where the owner keeps his copies: each binder, deck, or list his exports name.
select
    riffle_id('owner_location:' || binder) as location_id,
    {{ owner_space() }} as space_id,
    cast(null as varchar) as parent_id,
    binder as name,
    case any_value(binder_type) when 'binder' then 'binder' when 'deck' then 'deck' else 'other' end as kind
from {{ ref('int_private__lots') }}
where binder is not null and qty > 0
group by binder
