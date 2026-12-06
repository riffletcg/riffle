{# Completeness: a value every row of a source must carry is there. #}
{% test present(model, column_name) %}
{{ config(meta={'gate': 'required_values_missing'}) }}
select * from {{ model }} where {{ column_name }} is null
{% endtest %}
