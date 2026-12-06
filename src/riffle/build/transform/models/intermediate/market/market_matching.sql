-- How well each source of prices was matched to the catalog's products: of the ids its
-- newest capture prices, how many the external ids hold and how many no product claims.
-- A price whose id is not matched is left out of the prices, and counted here.
with newest as (
    select distinct source, scheme, external_id
    from {{ ref('int_market__observed') }}
    qualify capture_stamp = max(capture_stamp) over (partition by source)
)

select
    newest.source || ' prices' as source,
    count(*) as ids,
    count(matched.external_id) as matched,
    count(*) - count(matched.external_id) as unmatched,
    0 as ambiguous
from newest
left join {{ ref('external_ids') }} as matched
    on matched.source = newest.scheme and matched.external_id = newest.external_id and matched.entity = 'product'
group by newest.source
