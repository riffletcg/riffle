-- One card a row, as the data set gives it, for every capture of a card file. The data set
-- writes an empty text where a card has no value.
select
    capture_stamp,
    capture_at,
    capture_feed,
    split_part(capture_feed, '/', 2) as language_code,
    unique_id as fabcube_id,
    name,
    try_cast(nullif(pitch, '') as integer) as pitch,
    nullif(cost, '') as cost,
    nullif(power, '') as power,
    nullif(defense, '') as defense,
    nullif(health, '') as life,
    nullif(intelligence, '') as intellect,
    types,
    coalesce(card_keywords, []) as keywords,
    nullif(functional_text_plain, '') as rules_text,
    nullif(type_text, '') as type_line,
    coalesce(played_horizontally, false) as played_horizontally,
    map {
        'cc': [cc_legal, cc_banned, cc_suspended, cc_living_legend, false],
        'blitz': [blitz_legal, blitz_banned, blitz_suspended, blitz_living_legend, false],
        'commoner': [commoner_legal, commoner_banned, commoner_suspended, false, false],
        'll': [ll_legal, ll_banned, false, false, ll_restricted]
    } as said,
    printings
from {{ source('fabcube', 'cards__v1') }}
