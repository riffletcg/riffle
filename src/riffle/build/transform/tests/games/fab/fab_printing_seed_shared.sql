-- A seed check, which must find nothing before Flesh and Blood's ids are minted: no card id,
-- edition, and art variation, the seed of a printing's id, is printed for two cards.
{{ config(meta={'gate': 'seeds_in_doubt'}, tags=['game:fab', 'capability:identity']) }}
select capture_stamp, product_seed, list_sort(list(distinct name)) as cards
from {{ ref('int_fab__printings') }}
where product_seed is not null
group by capture_stamp, product_seed
having count(distinct item_id) > 1
