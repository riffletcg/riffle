-- One transaction for each card whose copies changed between two exports of the owner's
-- collection, dated by the later export, which is also when it was recorded. No scan and no
-- import of the core's wrote it: the exports are read whole, and their differences booked.
-- A transaction split from one card's mixed day is marked inferred.
select distinct
    transaction_id,
    {{ owner_space() }} as space_id,
    cast(capture_stamp as date) as date,
    kind,
    inferred,
    cast(null as varchar) as note,
    'manabox' as source,
    capture_stamp as recorded_at,
    cast(null as varchar) as scan_id,
    cast(null as varchar) as import_id
from {{ ref('int_private__changes') }}
