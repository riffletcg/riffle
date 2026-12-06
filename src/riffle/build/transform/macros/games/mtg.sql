{#
    Magic's own steps.
#}

{#
    The Riffle id of a row Scryfall knows by an id, through the id the row was first derived
    from. The scheme is a name; pass `named=false` to give it as an expression instead.
#}
{% macro mtg_id(scheme, value, named=true) %}
{%- set scheme = "'" ~ scheme ~ "'" if named else scheme -%}
riffle_id({{ scheme }} || ':' || coalesce((
    select renamed.first_id
    from {{ ref('int_mtg__aliases') }} as renamed
    where renamed.scheme = {{ scheme }} and renamed.renamed_id = {{ value }}
), {{ value }})){% endmacro %}

{# Colors in the game's own order, white, blue, black, red, green; a source lists them by letter. #}
{% macro wubrg(colors) %}list_filter(['W', 'U', 'B', 'R', 'G'], lambda color: list_contains(coalesce({{ colors }}, []), color)){% endmacro %}

{# How strongly a status binds: a card is as legal as its most bound printing says. #}
{% macro mtg_strength(status) %}case {{ status }} when 'banned' then 3 when 'restricted' then 2 when 'legal' then 1 else 0 end{% endmacro %}
