{# Validity: where a row has both, its first date or time is not after its second. #}
{% test in_order(model, first, second) %}
{{ config(meta={'gate': 'values_out_of_domain'}) }}
select {{ first }}, {{ second }} from {{ model }} where {{ first }} > {{ second }}
{% endtest %}
