-- Magic's sets: every set a printing names, and every set Scryfall lists. A capture of the
-- printings is read with the set list in force that day: the newest one made by then, or
-- the first one kept where none was.
with lists as (
    select distinct capture_stamp as listed_at
    from {{ ref('stg_scryfall__sets__v1') }}
),

in_force as (
    select
        days.capture_stamp,
        coalesce(
            (select max(lists.listed_at) from lists where lists.listed_at <= days.capture_stamp),
            (select min(lists.listed_at) from lists)
        ) as listed_at
    from {{ ref('int_mtg__days') }} as days
),

listed as (
    select in_force.capture_stamp, sets.* exclude (capture_stamp, capture_at)  -- noqa: RF02
    from in_force
    inner join {{ ref('stg_scryfall__sets__v1') }} as sets on sets.capture_stamp = in_force.listed_at
),

named as (
    select distinct capture_stamp, scryfall_set_id, set_code, set_name, set_type
    from {{ ref('int_mtg__printings') }}
),

observed as (
    select
        coalesce(named.capture_stamp, listed.capture_stamp) as capture_stamp,
        {{ mtg_id('scryfall_set', 'coalesce(named.scryfall_set_id, listed.scryfall_set_id)') }} as set_id,
        'mtg' as game_id,
        coalesce(listed.set_code, named.set_code) as code,
        coalesce(listed.set_name, named.set_name) as name,
        coalesce(listed.set_type, named.set_type) as set_type,
        cast(null as varchar) as region,
        listed.released_at,
        {{ mtg_id('scryfall_set', 'parent.scryfall_set_id') }} as parent_set_id,
        cast(null as varchar) as symbol,
        {{ compact("""{
            'block_code': listed.block_code,
            'block': listed.block,
            'printed_size': listed.printed_size,
            'digital': listed.digital,
            'foil_only': listed.foil_only,
            'nonfoil_only': listed.nonfoil_only,
            'icon_svg_uri': listed.icon_svg_uri,
            'mtgo_code': listed.mtgo_code,
            'arena_code': listed.arena_code,
            'tcgplayer_id': listed.tcgplayer_id
        }""") }} as extra
    from named
    full join listed
        on listed.capture_stamp = named.capture_stamp and listed.scryfall_set_id = named.scryfall_set_id
    left join listed as parent
        on parent.capture_stamp = listed.capture_stamp and parent.set_code = listed.parent_set_code
)

{{ seen('observed', ['set_id'], ref('int_mtg__days')) }}
