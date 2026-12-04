-- Each ruling on a card of the catalog, once, whatever number of captures held it. A
-- ruling on a card the catalog does not hold yet waits for the card.
select
    {{ mtg_id('scryfall_oracle', 'ruling.scryfall_oracle_id') }} as item_id,
    ruling.published_at,
    ruling.source,
    sha256(ruling.ruling) as text_sha256,
    'mtg' as game_id,
    ruling.ruling as text,
    cast(null as varchar) as edition_id,
    min(ruling.capture_stamp) as updated_at
from {{ ref('stg_scryfall__rulings__v1') }} as ruling
where ruling.scryfall_oracle_id is not null
    and ruling.published_at is not null
    and ruling.source is not null
    and ruling.ruling is not null
    and {{ mtg_id('scryfall_oracle', 'ruling.scryfall_oracle_id') }} in (
        select items.item_id from {{ ref('mtg__items') }} as items
    )
group by all
