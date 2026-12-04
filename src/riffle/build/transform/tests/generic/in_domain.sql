{#
    Validity: a value is one of those its column may hold. `each` checks every member of a
    list. An empty value is no value, and is not checked.
#}
{% test in_domain(model, column_name, values, each=false) %}
{{ config(meta={'gate': 'values_out_of_domain'}) }}
{%- set allowed -%}
[{% for value in values %}'{{ value }}'{{ ', ' if not loop.last }}{% endfor %}]
{%- endset -%}
select {{ column_name }}
from {{ model }}
{% if each -%}
where len(list_filter({{ column_name }}, lambda held: not list_contains({{ allowed }}, held))) > 0
{%- else -%}
where {{ column_name }} is not null and not list_contains({{ allowed }}, {{ column_name }})
{%- endif %}
{% endtest %}
