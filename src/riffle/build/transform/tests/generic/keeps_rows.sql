{#
    Completeness: a table holds no fewer rows than the build before it did, but for the
    share curation allows its gate. A first build has nothing to compare with.
#}
{% test keeps_rows(model, gate='catalog_rows_lost') %}
{{ config(meta={'gate': gate}) }}
select before.rows as rows_before, now.rows as rows_now
from {{ source('build', 'previous') }} as before
cross join (select count(*) as rows from {{ model }}) as now
where before.relation = '{{ model.identifier }}'
    and before.rows - now.rows > {{ threshold(gate) }} * before.rows
{% endtest %}
