-- The events whose deck lists are published, each from the newest capture of its page that
-- held lists. The source's own name for a row is kept in `source`, so a release can leave
-- out the rows of a source it may not publish.
select
    riffle_id('mtgo_event:' || slug) as event_id,
    'mtgo' as source,
    name,
    format,
    kind,
    day as date,
    cast(null as integer) as players,
    'https://www.mtgo.com/decklist/' || slug as url,
    capture_sha256,
    'mtg' as game_id,
    capture_stamp as updated_at
from {{ ref('stg_mtgo__events__v1') }}
qualify capture_stamp = max(capture_stamp) over (partition by slug)
