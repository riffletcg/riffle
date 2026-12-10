-- An id Scryfall renamed, with the id its row was first derived from, so the row keeps its
-- Riffle id. A person records a rename in curation; a migration is one too when the old id
-- was held and no capture held both ids, since the new id then names the same row. A chain
-- of renames is followed to its first id.
with recursive steps as (
    select 'scryfall' as scheme, new_id as renamed_id, old_id as previous_id
    from {{ ref('int_mtg__migrations') }}
    where strategy = 'merge' and new_id is not null and old_held and not held_together
    union
    select scheme, renamed_id, first_id as previous_id
    from {{ source('curation', 'aliases') }}
),

followed as (
    select scheme, renamed_id, previous_id, 1 as step
    from steps
    union all
    select followed.scheme, followed.renamed_id, steps.previous_id, followed.step + 1 as step
    from followed
    inner join steps on steps.scheme = followed.scheme and steps.renamed_id = followed.previous_id
    where followed.step < 64
)

select scheme, renamed_id, arg_max(previous_id, step) as first_id
from followed
group by all
