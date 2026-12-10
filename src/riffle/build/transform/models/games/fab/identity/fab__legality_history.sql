-- How each card's status in each format has changed. A status the captures show holds from
-- the day of the first capture that held it until the day of the first that held another,
-- as when a hero becomes a Living Legend. A change a person recorded from its announcement
-- holds from the day it took effect.
with observed as (
    select
        said.capture_stamp,
        said.capture_at,
        said.format,
        said.item_id,
        case when len(formats.markets) = 1 then formats.markets[1] else 'all' end as market,
        said.status
    from {{ ref('int_fab__statuses') }} as said
    inner join {{ source('curation', 'formats') }} as formats
        on formats.game_id = 'fab' and formats.format = said.format
),

held as (
    {{ runs('observed', ['format', 'item_id', 'market'], ['status']) }}
)

select
    'fab' as game_id,
    format,
    item_id,
    market,
    cast(began as date) as valid_from,
    recorded_at,
    status,
    cast(ended as date) as valid_to,
    'observed' as valid_from_basis,
    cast(null as varchar) as announcement_url,
    recorded_at as updated_at
from held

union all

select
    'fab' as game_id,
    changes.format,
    riffle_id('fab_card:' || changes.id) as item_id,
    case when len(formats.markets) = 1 then formats.markets[1] else 'all' end as market,
    changes.effective as valid_from,
    cast(changes.announced as timestamp) as recorded_at,
    changes.status,
    cast(null as date) as valid_to,
    'announced' as valid_from_basis,
    changes.url as announcement_url,
    cast(changes.announced as timestamp) as updated_at
from {{ source('curation', 'legality_changes') }} as changes
inner join {{ source('curation', 'formats') }} as formats
    on formats.game_id = changes.game_id and formats.format = changes.format
where changes.game_id = 'fab'
