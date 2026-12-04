-- What each card is in each format curation defines, in the market the format is played in.
with observed as (
    select
        said.capture_stamp,
        'fab' as game_id,
        said.format,
        said.item_id,
        case when len(formats.markets) = 1 then formats.markets[1] else 'all' end as market,
        said.status
    from {{ ref('int_fab__statuses') }} as said
    inner join {{ source('curation', 'formats') }} as formats
        on formats.game_id = 'fab' and formats.format = said.format
)

{{ seen('observed', ['game_id', 'format', 'item_id', 'market'], ref('int_fab__days')) }}
