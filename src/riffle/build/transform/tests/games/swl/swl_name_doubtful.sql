-- A seed check, which must find nothing before Legion's ids are minted: no unit's or
-- upgrade's printed name holds a character the build would normalise otherwise than the
-- core does.
{{ config(meta={'gate': 'seeds_in_doubt'}, tags=['game:swl', 'capability:identity']) }}
select capture_stamp, name
from {{ ref('int_swl__units') }}
where seed_name_doubtful(name)
union all
select capture_stamp, name
from {{ ref('int_swl__upgrades') }}
where seed_name_doubtful(name)
