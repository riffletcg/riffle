-- One line a row of each deck list: a card by the name the source gives it and how many,
-- in the main deck or the sideboard. A card the source lists twice in one section is one
-- line, and lines are numbered through the list in the order the source gives them.
with cards as (
    select
        list_id, 'main' as section, 1 as part, unnest(main_deck) as card,
        generate_subscripts(main_deck, 1) as position
    from {{ ref('int_metagame__lists') }}
    union all
    select
        list_id, 'sideboard' as section, 2 as part, unnest(sideboard_deck) as card,
        generate_subscripts(sideboard_deck, 1) as position
    from {{ ref('int_metagame__lists') }}
),

named as (
    select
        list_id,
        section,
        part,
        position,
        coalesce(card.card_attributes.card_name, card.card_name) as name,
        coalesce(try_cast(card.qty as integer), try_cast(card.quantity as integer)) as qty
    from cards
),

merged as (
    select list_id, section, name, min(part) as part, min(position) as position, sum(qty) as qty
    from named
    where name is not null
    group by list_id, section, name
)

select
    list_id,
    section,
    cast(row_number() over (partition by list_id order by part, position) as smallint) as line,
    name,
    cast(qty as integer) as qty
from merged
