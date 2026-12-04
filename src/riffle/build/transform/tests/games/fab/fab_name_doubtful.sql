-- A seed check, which must find nothing before Flesh and Blood's ids are minted: no card's
-- printed name holds a character the build would normalise otherwise than the core does.
{{ config(meta={'gate': 'seeds_in_doubt'}, tags=['game:fab', 'capability:identity']) }}
select capture_stamp, fabcube_id, name
from {{ ref('int_fab__cards') }}
where seed_name_doubtful(name)
