-- Accuracy: a source's share of matched ids has not fallen since the build before, by more
-- than curation allows. A wrong match is silent, and a falling share is how it shows.
{{ config(meta={'gate': 'match_rate_fell'}) }}
select now.source, before.matched / before.ids as share_before, now.matched / now.ids as share_now
from {{ ref('matching') }} as now
inner join {{ source('build', 'previous_matching') }} as before on before.source = now.source
where before.ids > 0
    and now.ids > 0
    and before.matched / before.ids - now.matched / now.ids > {{ threshold('match_rate_fell') }}
