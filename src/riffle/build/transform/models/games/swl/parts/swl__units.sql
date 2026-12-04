-- A Legion unit as a unit: its faction, its keywords, and its rank, the place in an army
-- that the game's army rules count units by.
with observed as (
    select
        capture_stamp,
        item_id,
        'swl' as game_id,
        faction,
        keywords,
        rank as role,
        {{ compact("{'upgrade_bar': upgrade_bar}") }} as extra
    from {{ ref('int_swl__units') }}
)

{{ seen('observed', ['item_id'], ref('int_swl__days')) }}
