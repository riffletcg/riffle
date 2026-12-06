-- One transaction for each card whose copies changed between two exports of the owner's
-- collection, dated by the later export, which is also when it was recorded.
select distinct
    transaction_id,
    {{ owner_space() }} as space_id,
    cast(capture_stamp as date) as date,
    kind,
    cast(null as varchar) as note,
    'manabox' as source,
    capture_stamp as recorded_at
from {{ ref('int_private__changes') }}
