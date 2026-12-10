-- Legion's profiles, each under every edition of its rules: a card's statistics are what
-- every points document prices.
with observed as (
    select distinct
        held.capture_stamp,
        held.profile_id,
        editions.edition_id,
        'swl' as game_id,
        held.profile_type,
        held.name,
        held.characteristics,
        cast(null as varchar[]) as phases,
        cast(null as varchar) as spoken_text
    from {{ ref('int_swl__profiles') }} as held
    inner join {{ ref('int_swl__editions_held') }} as editions on editions.capture_stamp = held.capture_stamp
)

{{ seen('observed', ['profile_id', 'edition_id'], ref('int_swl__days')) }}
