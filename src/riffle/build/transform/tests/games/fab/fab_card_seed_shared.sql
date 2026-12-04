-- A seed check, which must find nothing before Flesh and Blood's ids are minted: no two of
-- the data set's cards share a printed name and pitch, the seed of a card's id.
{{ config(meta={'gate': 'seeds_in_doubt'}, tags=['game:fab', 'capability:identity']) }}
select capture_stamp, seed_value, list_sort(list(distinct fabcube_id)) as cards
from {{ ref('int_fab__cards') }}
group by capture_stamp, seed_value
having count(distinct fabcube_id) > 1
