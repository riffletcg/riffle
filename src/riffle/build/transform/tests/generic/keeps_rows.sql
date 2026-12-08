{#
    Completeness: a table holds no fewer rows than the build before it did, but for the
    share curation allows its gate. A first build has nothing to compare with. A table
    counted over spans of days (its `days` column) may be gated by part: `all_time` its rows
    over every event (`days = 0`), which only ever grow, and `rolling` the rest, which lose
    what leaves a span.
#}
{% test keeps_rows(model, gate='catalog_rows_lost', span=none) %}
{% set parts = {
    none: ['before.rows', 'true'],
    'all_time': ['before.all_time_rows', 'days = 0'],
    'rolling': ['before.rows - before.all_time_rows', 'days <> 0'],
} %}
{{ config(meta={'gate': gate}) }}
select before.rows as rows_before, now.rows as rows_now
from (
    select {{ parts[span][0] }} as rows
    from {{ source('build', 'previous') }} as before
    where before.relation = '{{ model.identifier }}'
) as before
cross join (select count(*) as rows from {{ model }} where {{ parts[span][1] }}) as now
where before.rows - now.rows > {{ threshold(gate) }} * before.rows
{% endtest %}
