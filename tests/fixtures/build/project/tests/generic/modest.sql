{# A gate at warn: a very high price is said and holds nothing. #}
{% test modest(model, column_name) %}
{{ config(meta={'gate': 'match_rate_fell'}) }}
select {{ column_name }} from {{ model }} where {{ column_name }} > 1000000
{% endtest %}
