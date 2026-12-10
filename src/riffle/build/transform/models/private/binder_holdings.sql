-- The lots each binder holds now: those the newest export holds copies of.
select
    riffle_id('owner_binder:' || binder) as binder_id,
    riffle_id('owner_holding:' || lot) as holding_id
from {{ ref('int_private__lots') }}
where binder is not null
    and binder_type = 'binder'
    and qty > 0
    and export = (select max(lots.export) from {{ ref('int_private__lots') }} as lots)
