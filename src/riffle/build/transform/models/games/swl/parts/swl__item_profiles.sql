-- Which profiles each Legion unit and upgrade has under each edition, and for a unit's own
-- statistics how many models have them.
with observed as (
    select distinct
        held.capture_stamp,
        held.item_id,
        held.profile_id,
        editions.edition_id,
        'swl' as game_id,
        held.count
    from {{ ref('int_swl__profiles') }} as held
    inner join {{ ref('int_swl__editions_held') }} as editions on editions.capture_stamp = held.capture_stamp
)

{{ seen('observed', ['item_id', 'profile_id', 'edition_id'], ref('int_swl__days')) }}
