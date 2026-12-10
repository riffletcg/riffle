-- One Magic Online card a row by its id, as GoatBots' newest card definitions give it.
select
    key as mtgo_id,
    name,
    cardset as set_code,
    coalesce(foil, 0) = 1 as foil
from {{ source('goatbots', 'cards__v1') }}
qualify capture_stamp = max(capture_stamp) over ()
