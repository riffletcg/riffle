-- The vendors whose prices are kept, as curation declares them. A vendor's source is the one
-- its own prices come from first; others may carry its prices too.
select
    vendor,
    name,
    market,
    currency,
    sources[1] as source,
    attribution,
    affiliate,
    {{ as_of() }} as updated_at
from {{ source('curation', 'vendors') }}
