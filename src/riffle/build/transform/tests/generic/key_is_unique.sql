{# Uniqueness: no two rows of a table share its key, which the table's own properties name. #}
{% test key_is_unique(model) %}
{{ config(meta={'gate': 'duplicate_keys'}) }}
{%- set key = [] -%}
{%- if execute -%}
{%- set key = graph.nodes['model.' ~ project_name ~ '.' ~ model.identifier].config.meta.key -%}
{%- endif -%}
select {{ key | join(', ') }}, count(*) as copies
from {{ model }}
group by all
having count(*) > 1
{% endtest %}
