-- Validity: every format Scryfall gives a status in has a definition in curation. A format
-- without one has no rows in the legality tables, so a new format shows here first.
{{ config(meta={'gate': 'format_undefined'}, tags=['game:mtg', 'capability:identity']) }}
select said.format, count(*) as statuses
from {{ ref('int_mtg__statuses') }} as said
where said.format not in (
        select formats.format from {{ source('curation', 'formats') }} as formats where formats.game_id = 'mtg'
    )
group by said.format
