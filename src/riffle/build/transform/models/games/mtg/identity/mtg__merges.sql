-- Each row of Magic's that was folded into another, and the row that stands for it now.
select
    kinds.entity,
    {{ mtg_id('merged.scheme', 'merged.retired_id', named=false) }} as retired_id,
    'mtg' as game_id,
    {{ mtg_id('merged.scheme', 'merged.survivor_id', named=false) }} as survivor_id,
    merged.source,
    merged.recorded_at,
    merged.recorded_at as updated_at
from {{ ref('int_mtg__merges') }} as merged
inner join (
    values
        ('scryfall_oracle', 'item'),
        ('scryfall', 'product'),
        ('scryfall_set', 'set'),
        ('scryfall_illustration', 'illustration')
) as kinds (scheme, entity) on kinds.scheme = merged.scheme
