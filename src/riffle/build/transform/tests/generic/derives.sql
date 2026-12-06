{#
    Consistency: an id is the one the id function gives for an id some source knows the row
    by, which the table of external ids holds.
#}
{% test derives(model, column_name, entity) %}
{{ config(meta={'gate': 'unresolved_rows'}) }}
select made.{{ column_name }}
from {{ model }} as made
where not exists (
    select 1
    from {{ ref('external_ids') }} as known
    where known.entity = '{{ entity }}'
        and known.riffle_id = made.{{ column_name }}
        and riffle_id(known.source || ':' || known.external_id) = made.{{ column_name }}
)
{% endtest %}
