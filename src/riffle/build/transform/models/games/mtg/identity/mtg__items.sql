-- What a Magic card, token, or emblem is, whatever it is printed on.
with observed as (
    select
        card.capture_stamp,
        card.item_id,
        'mtg' as game_id,
        card.component,
        card.name,
        card.collectible,
        {{ mtg_id('scryfall_oracle', 'merged.survivor_id') }} as merged_into
    from {{ ref('int_mtg__cards') }} as card
    left join {{ ref('int_mtg__merges') }} as merged
        on merged.scheme = 'scryfall_oracle' and merged.retired_id = card.scryfall_oracle_id
),

reduced as (
    {{ seen('observed', ['item_id'], ref('int_mtg__days')) }}
)

-- A row folded into another stands for it from then on; it is not retired.
select * replace (case when merged_into is null then retired_at end as retired_at)
from reduced
