select
    'example' as source,
    count(*) as ids,
    count(*) as matched,
    cast(0 as bigint) as unmatched,
    cast(0 as bigint) as ambiguous
from {{ ref('names') }}
