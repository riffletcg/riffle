{#
    A shared table holds the rows of every game that gives it some. A game gives a table
    rows with a model named <game>__<table>, and the build says which games do in the
    variable `providers`. A table no game gives rows to is built with its columns and no
    rows, so a reader finds every table of the contract in every build.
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

{# A table with the columns its contract gives and no rows, for one no source fills yet. #}
{% macro empty() %}
select
{%- for name, column in model.columns.items() %}
    cast(null as {{ column.data_type }}) as {{ name }}{{ ',' if not loop.last }}
{%- endfor %}
where false
{%- endmacro %}
