{#
    Reduce a row's sightings to the runs of captures over which its values stayed the same.

    `observed` has one row per key for each capture that held it, with `capture_stamp`,
    `capture_at`, and the values. Each run gives the key, the values, `began` (the stamp of
    the capture that first held them), `recorded_at` (when that capture was made), and
    `ended` (the stamp where the next run began; empty for the run still going).
#}
{% macro runs(observed, key, values) %}
select
    *,
    lead(began) over (partition by {{ key | join(', ') }} order by began) as ended
from (
    select
        {{ key | join(', ') }},
        {{ values | join(', ') }},
        min(capture_stamp) as began,
        min(capture_at) as recorded_at
    from (
        select *, sum(cast(begins as integer)) over (
            partition by {{ key | join(', ') }} order by capture_stamp
        ) as run
        from (
            select
                *,
                hash({{ values | join(', ') }}) is distinct from lag(hash({{ values | join(', ') }})) over (
                    partition by {{ key | join(', ') }} order by capture_stamp
                ) as begins
            from {{ observed }}
        )
    )
    group by {{ key | join(', ') }}, {{ values | join(', ') }}, run
)
{% endmacro %}
