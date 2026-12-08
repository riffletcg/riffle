{#
    A shared table holds the rows of every game that gives it some. A game gives a table
    rows with a model named <game>__<table>, and the build says which games do in the
    variable `providers`. A table no game gives rows to is built with its columns and no
    rows, so a reader finds every table of the contract in every build. A column whose meta
    says `computed` is one the table's own model works out over every game's rows, so no
    game gives it.
#}
{% macro shared(table) %}
{%- set games = var('providers').get(table, []) -%}
{%- if games -%}
{%- for game in games %}
select * from {{ ref(game ~ '__' ~ table) }}{{ ' union all by name' if not loop.last }}
{%- endfor -%}
{%- else -%}
{{ empty() }}
{%- endif -%}
{% endmacro %}

{# The names of the columns a game gives a shared table: all of them but those it computes. #}
{% macro given(columns) %}
{{- return(columns.values() | rejectattr('meta.computed') | map(attribute='name') | list) -}}
{% endmacro %}

{# A table with the columns a source would give it and no rows, for one no source fills yet. #}
{% macro empty() %}
select
{%- for name in given(model.columns) %}
    cast(null as {{ model.columns[name].data_type }}) as {{ name }}{{ ',' if not loop.last }}
{%- endfor %}
where false
{%- endmacro %}
