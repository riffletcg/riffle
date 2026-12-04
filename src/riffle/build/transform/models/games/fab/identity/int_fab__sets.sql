-- Flesh and Blood's sets for every capture of the card file: every set a printing names,
-- and every set the set file lists. A capture of the cards is read with the set file in
-- force that day: the newest one made by then, or the first one kept where none was. A set
-- came out with its first edition.
with lists as (
    select distinct capture_stamp as listed_at
    from {{ ref('stg_fabcube__sets__v1') }}
),

in_force as (
    select
        days.capture_stamp,
        coalesce(
            (select max(lists.listed_at) from lists where lists.listed_at <= days.capture_stamp),
            (select min(lists.listed_at) from lists)
        ) as listed_at
    from {{ ref('int_fab__days') }} as days
),

listed as (
    select
        in_force.capture_stamp,
        sets.set_code,
        any_value(sets.name) as name,
        min(sets.released_at) as released_at,
        list_sort(list_distinct(list(sets.edition_code) filter (where sets.edition_code is not null)))
            as editions
    from in_force
    inner join {{ ref('stg_fabcube__sets__v1') }} as sets on sets.capture_stamp = in_force.listed_at
    group by all
),

named as (
    select distinct capture_stamp, set_code
    from {{ ref('int_fab__printings') }}
)

select
    coalesce(named.capture_stamp, listed.capture_stamp) as capture_stamp,
    riffle_id('fab_set:' || coalesce(named.set_code, listed.set_code)) as set_id,
    'fab' as game_id,
    coalesce(named.set_code, listed.set_code) as code,
    coalesce(listed.name, named.set_code) as name,
    cast(null as varchar) as set_type,
    cast(null as varchar) as region,
    listed.released_at,
    cast(null as varchar) as parent_set_id,
    cast(null as varchar) as symbol,
    {{ compact("{'editions': listed.editions}") }} as extra
from named
full join listed on listed.capture_stamp = named.capture_stamp and listed.set_code = named.set_code
