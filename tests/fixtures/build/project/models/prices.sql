select
    name,
    arg_max(cents, capture_stamp) as cents,
    cast(max(capture_stamp) as date) as day,
    [case when arg_max(cents, capture_stamp) >= 1000 then 'dear' else 'cheap' end] as tags
from {{ ref('observed') }}
group by name
