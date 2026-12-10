-- How each side of each card has read: its name, its type line, and its rules text, from
-- the day of the first capture that held them until the day of the first that held others.
with observed as (
    select
        card.capture_stamp,
        card.capture_at,
        card.item_id,
        cast({{ face_numbers('card.faces') }} as smallint) as face,
        {{ faces_of('card.faces') }} as side,
        card.name as card_name,
        card.type_line as card_type_line,
        card.oracle_text
    from {{ ref('int_mtg__cards') }} as card
),

read as (
    select
        capture_stamp,
        capture_at,
        item_id,
        face,
        coalesce(side.name, card_name) as name,
        coalesce(side.type_line, card_type_line) as type_line,
        coalesce(side.oracle_text, oracle_text) as rules_text
    from observed
),

held as (
    {{ runs('read', ['item_id', 'face'], ['name', 'type_line', 'rules_text']) }}
)

select
    item_id,
    face,
    cast(began as date) as valid_from,
    recorded_at,
    'mtg' as game_id,
    name,
    type_line,
    rules_text,
    cast(ended as date) as valid_to,
    'observed' as valid_from_basis,
    recorded_at as updated_at
from held
