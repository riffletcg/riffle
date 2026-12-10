-- One set a row, as Scryfall lists it, for every capture of a page of the set list.
select
    capture_stamp,
    capture_at,
    id as scryfall_set_id,
    code as set_code,
    name as set_name,
    set_type,
    released_at,
    parent_set_code,
    block_code,
    block,
    card_count,
    printed_size,
    digital,
    foil_only,
    nonfoil_only,
    icon_svg_uri,
    mtgo_code,
    arena_code,
    tcgplayer_id
from {{ source('scryfall', 'sets__v1') }}
