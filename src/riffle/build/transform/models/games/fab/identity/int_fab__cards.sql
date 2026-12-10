-- One card a row for every capture of the card file, with its Riffle id and its type line
-- read into classes, talents, card types, and the rest, in the order the data set gives
-- them. A card is named by its printed name and pitch, the identity the game itself uses,
-- so the three cards of a pitch triplet are three items.
with words as (
    select capture_stamp, fabcube_id, unnest(types) as word, generate_subscripts(types, 1) as place
    from {{ ref('stg_fabcube__cards__v1') }}
),

read as (
    select
        words.capture_stamp,
        words.fabcube_id,
        list(vocabulary.value order by words.place) filter (where vocabulary.kind = 'class') as classes,
        list(vocabulary.value order by words.place) filter (where vocabulary.kind = 'talent') as talents,
        list(vocabulary.value order by words.place) filter (where vocabulary.kind = 'card_type') as card_types,
        list(lower(words.word) order by words.place) filter (where vocabulary.kind is null) as subtypes
    from words
    left join {{ ref('int_fab__vocabulary') }} as vocabulary
        on vocabulary.code = words.word and vocabulary.kind in ('class', 'talent', 'card_type')
    group by words.capture_stamp, words.fabcube_id
),

seeded as (
    select
        card.*,
        seed_name(card.name) || ':' || coalesce(cast(card.pitch as varchar), 'none') as seed_value,
        coalesce(read.classes, []) as classes,
        coalesce(read.talents, []) as talents,
        coalesce(read.card_types, []) as card_types,
        coalesce(read.subtypes, []) as subtypes
    from {{ ref('stg_fabcube__cards__v1') }} as card
    left join read on read.capture_stamp = card.capture_stamp and read.fabcube_id = card.fabcube_id
)

select
    riffle_id('fab_card:' || seed_value) as item_id,
    *,
    case when list_contains(card_types, 'token') then 'token' else 'card' end as component
from seeded
