-- An id of another source that more than one row of Magic's claims in one capture. Which
-- row it belongs to cannot be told, so it is left out of the external ids and counted
-- until a person settles it in curation.
select feed, capture_stamp, source, external_id, count(distinct riffle_id) as claimants
from {{ ref('int_mtg__claims') }}
group by all
having count(distinct riffle_id) > 1
