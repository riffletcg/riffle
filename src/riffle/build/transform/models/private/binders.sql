-- The owner's binders: the places his exports name as binders, kept private.
select
    riffle_id('owner_binder:' || binder) as binder_id,
    {{ owner_space() }} as space_id,
    binder as name,
    'private' as visibility,
    false as open_to_trade
from {{ ref('int_private__lots') }}
where binder is not null and binder_type = 'binder' and qty > 0
group by binder
