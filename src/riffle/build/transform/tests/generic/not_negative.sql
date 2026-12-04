{# Validity: a number is not below zero. #}
{% test not_negative(model, column_name) %}
{{ config(meta={'gate': 'values_out_of_domain'}) }}
select {{ column_name }} from {{ model }} where {{ column_name }} < 0
{% endtest %}
