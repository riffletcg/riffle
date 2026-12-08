-- What each Legion unit may take: an upgrade of each type its upgrade bar has a slot for,
-- as many as it has slots of that type, unless the upgrade is restricted to other units.
with slots as (
    select capture_stamp, item_id, name, title, slot, count(*) as slots
    from (select capture_stamp, item_id, name, title, unnest(upgrade_bar) as slot from {{ ref('int_swl__units') }})
    group by all
),

observed as (
    select
        slots.capture_stamp,
        slots.item_id,
        upgrades.item_id as option_id,
        slots.slot as option_group,
        editions.edition_id,
        'swl' as game_id,
        0 as min,
        cast(slots.slots as integer) as max
    from slots
    inner join {{ ref('int_swl__upgrades') }} as upgrades
        on upgrades.capture_stamp = slots.capture_stamp
            and upgrades.upgrade_type = slots.slot
            and (
                len(upgrades.restricted_to) = 0
                or list_contains(upgrades.restricted_to, slots.name)
                or list_contains(upgrades.restricted_to, slots.title)
            )
    inner join {{ ref('int_swl__editions_held') }} as editions on editions.capture_stamp = slots.capture_stamp
)

{{ seen('observed', ['item_id', 'option_id', 'option_group', 'edition_id'], ref('int_swl__days')) }}
