-- What each card is in each format curation defines. A format played in one market has its
-- statuses there; any other format's hold in every market.
with observed as (
    select
        said.capture_stamp,
        'mtg' as game_id,
        said.format,
        said.item_id,
        case when len(formats.markets) = 1 then formats.markets[1] else 'all' end as market,
        said.status
    from {{ ref('int_mtg__statuses') }} as said
    inner join {{ source('curation', 'formats') }} as formats
        on formats.game_id = 'mtg' and formats.format = said.format
)

{{ seen('observed', ['game_id', 'format', 'item_id', 'market'], ref('int_mtg__days')) }}
