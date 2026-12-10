{#
    Validity: a value is one its game declares in curation, in the list `field` of the
    game's row. `each` checks every member of a list; `also` are values every game may use.
#}
{% test in_curated_domain(model, column_name, field, each=false, also=[]) %}
{{ config(meta={'gate': 'values_out_of_domain'}) }}
{%- set allowed -%}
list_concat(games.{{ field }}, [{% for value in also %}'{{ value }}'{{ ', ' if not loop.last }}{% endfor %}]::varchar[])
{%- endset -%}
select checked.game_id, checked.{{ column_name }}
from {{ model }} as checked
left join {{ source('curation', 'games') }} as games on games.game_id = checked.game_id
{% if each -%}
where games.game_id is null
    or len(list_filter(checked.{{ column_name }}, lambda held: not list_contains({{ allowed }}, held))) > 0
{%- else -%}
where checked.{{ column_name }} is not null
    and (games.game_id is null or not list_contains({{ allowed }}, checked.{{ column_name }}))
{%- endif %}
{% endtest %}
