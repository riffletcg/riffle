{# Consistency: a value that points at a row of another table finds one there. #}
{% test resolves(model, column_name, to, field) %}
{{ config(meta={'gate': 'unresolved_rows'}) }}
select pointing.{{ column_name }}
from {{ model }} as pointing
where pointing.{{ column_name }} is not null
    and not exists (select 1 from {{ to }} as found where found.{{ field }} = pointing.{{ column_name }})
{% endtest %}
