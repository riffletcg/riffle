-- One cost a row, of a unit or an upgrade in one dated points document, for every capture
-- of the points file.
with documents as (
    select capture_stamp, capture_at, document, title, units, upgrades
    from {{ source('legion', 'points__v1') }}
),

units as (
    select capture_stamp, capture_at, document, title, unnest(units) as cost
    from documents
),

upgrades as (
    select capture_stamp, capture_at, document, title, unnest(upgrades) as cost
    from documents
)

select
    capture_stamp, capture_at, document, title, 'unit' as kind,
    cost.title as unit_title, cost.subtitle as unit_subtitle,
    cast(null as varchar) as upgrade_type, cast(null as varchar) as upgrade_name, cost.points as amount
from units
union all
select
    capture_stamp, capture_at, document, title, 'upgrade',
    null, null, cost.type, cost.name, cost.points
from upgrades
