{#
    Reduce a row's sightings to the row and when it was seen.

    `observed` has one row per key for each capture that held it, with `capture_stamp` and
    every column of the table but the four this macro makes and those the table computes
    (see `given`). The table is the model itself, or for a game's model named <game>__<table>
    the shared table it gives rows to. `days` has the stamp of every capture of the feed the
    rows come from. The row keeps the values of the last capture that held it. `first_seen`
    and `last_seen` are the stamps of the first and last such captures, `retired_at` the
    stamp of the first capture after them, which did not hold the row, and `updated_at` the
    stamp of the capture where the row last changed: where its values last differed from the
    capture before, or where it was retired.
#}
{% macro seen(observed, key, days) %}
{%- set made = ['first_seen', 'last_seen', 'retired_at', 'updated_at'] -%}
{%- set kept = [] -%}
{%- if execute -%}
{%- set table = graph.nodes['model.' ~ project_name ~ '.' ~ model.name.split('__')[-1]] -%}
{%- for name in given(table.columns) if name not in key and name not in made -%}
{%- do kept.append(name) -%}
{%- endfor -%}
{%- endif -%}
select
    {{ key | join(', ') }},
    {{ kept | join(', ') }},
    first_seen,
    last_seen,
    retired_at,
    greatest(changed_at, coalesce(retired_at, changed_at)) as updated_at
from (
    select
        *,
        (
            select min(later.capture_stamp)
            from {{ days }} as later
            where later.capture_stamp > spanned.last_seen
        ) as retired_at
    from (
        select
            *,
            min(capture_stamp) over held as first_seen,
            max(capture_stamp) over held as last_seen,
            max(case when changed then capture_stamp end) over held as changed_at
        from (
            select
                *,
                hash({{ kept | join(', ') }}) is distinct from lag(hash({{ kept | join(', ') }})) over (
                    partition by {{ key | join(', ') }} order by capture_stamp
                ) as changed
            from {{ observed }}
        )
        window held as (partition by {{ key | join(', ') }})
        qualify capture_stamp = max(capture_stamp) over held
    ) as spanned
)
{% endmacro %}

{# The stamp of the newest capture a build read: when a row no capture dates is as of. #}
{% macro as_of() %}(select max(stamp) from {{ source('build', 'inputs') }}){% endmacro %}
