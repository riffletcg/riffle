-- One shared game a row. The feed is read as a stream, so a row may come in more than one
-- capture; the newest is kept.
select
    capture_stamp,
    row_id,
    consent_version,
    contributor,
    game_id,
    format,
    played_on,
    won,
    list_distinct(deck) as deck,
    list_distinct(coalesce(opening, [])) as opening,
    list_distinct(list_concat(coalesce(opening, []), coalesce(drawn, []))) as seen
from {{ source('consented', 'games__v1') }}
qualify capture_stamp = max(capture_stamp) over (partition by row_id)
