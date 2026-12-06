-- A row of Magic's that was folded into another, by the two ids its source knew them by.
-- A migration is a merge when one capture held both ids: two rows became one. A person
-- records the merges a source says nowhere a build can read.
select
    'scryfall' as scheme,
    old_id as retired_id,
    new_id as survivor_id,
    'scryfall_migrations' as source,
    recorded_at
from {{ ref('int_mtg__migrations') }}
where strategy = 'merge' and new_id is not null and held_together

union all

select
    merged.scheme,
    merged.retired_id,
    merged.survivor_id,
    'curation' as source,
    {{ as_of() }} as recorded_at
from {{ source('curation', 'merges') }} as merged
where merged.scheme in (select seeds.scheme from {{ source('curation', 'seeds') }} as seeds where seeds.game_id = 'mtg')
