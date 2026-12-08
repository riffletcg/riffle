-- Each id a source knows a row of Magic's by, with the row. An id more than one row claims
-- is left out.
with clear as (
    select claims.*, 'mtg' as game_id
    from {{ ref('int_mtg__claims') }} as claims
    anti join {{ ref('int_mtg__ambiguous') }} as ambiguous
        on ambiguous.feed = claims.feed
            and ambiguous.capture_stamp = claims.capture_stamp
            and ambiguous.source = claims.source
            and ambiguous.external_id = claims.external_id
),

from_scryfall as (
    select * exclude (feed) from clear where feed = 'scryfall'
),

from_mtgjson as (
    select * exclude (feed) from clear where feed = 'mtgjson'
),

by_scryfall as (
    {{ seen('from_scryfall', ['source', 'external_id'], ref('int_mtg__days')) }}
),

by_mtgjson as (
    {{ seen('from_mtgjson', ['source', 'external_id'], ref('int_mtg__mtgjson_days')) }}
)

select * from by_scryfall
union all by name
-- An id both sources carry is dated by Scryfall's captures, the source the rows come from.
select * from by_mtgjson
where
    (by_mtgjson.source, by_mtgjson.external_id)
    not in (select (by_scryfall.source, by_scryfall.external_id) from by_scryfall)
