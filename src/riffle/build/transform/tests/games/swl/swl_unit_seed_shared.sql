-- A seed check, which must find nothing before Legion's ids are minted: no two units share a
-- printed title and subtitle, the seed of a unit's id, as they would if two factions
-- printed one; nor two upgrade cards a name.
{{ config(meta={'gate': 'seeds_in_doubt'}, tags=['game:swl', 'capability:identity']) }}
select capture_stamp, 'unit' as kind, seed_value, list_sort(list(faction)) as held_by
from {{ ref('int_swl__units') }}
group by capture_stamp, seed_value
having count(*) > 1
union all
select capture_stamp, 'upgrade', seed_value, list_sort(list(upgrade_type))
from {{ ref('int_swl__upgrades') }}
group by capture_stamp, seed_value
having count(*) > 1
