-- A seed check, which must find nothing before Flesh and Blood's ids are minted: every
-- edition, art variation, and foiling the data set codes a printing with is one the game's
-- vocabulary knows, so no printing goes without an id or a finish.
{{ config(meta={'gate': 'seeds_in_doubt'}, tags=['game:fab', 'capability:identity']) }}
select capture_stamp, printed_id, edition_code, art_variation_codes, foiling_code
from {{ ref('int_fab__printings') }}
where edition is null or not art_known or finish is null
