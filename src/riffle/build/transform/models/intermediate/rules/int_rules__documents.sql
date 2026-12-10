-- Each version of every publisher's rules document, read from the newest capture that holds it,
-- with the game, kind, and title its source's definition gives it. A document that says no
-- version is named by the day it takes effect, or else by the day it was first captured; it
-- was published when the first capture of that version was made, and holds from the day it
-- takes effect, or else from that day.
with captured as (
    select * from {{ ref('stg_wizards__documents__v1') }}
    union all by name
    select * from {{ ref('stg_legendstory__documents__v1') }}
),

named as (
    select
        captured.*,
        listed.game_id,
        listed.kind,
        listed.title,
        coalesce(
            captured.version,
            cast(captured.effective_from as varchar),
            cast(cast(captured.capture_stamp as date) as varchar)
        ) as named_version
    from captured
    inner join {{ source('curation', 'rules_documents') }} as listed
        on listed.source = captured.source and listed.feed = captured.capture_feed
)

select
    riffle_id('rules_document:' || game_id || ':' || capture_feed || ':' || named_version) as document_id,
    game_id,
    kind,
    title,
    named_version as version,
    source,
    url,
    form,
    cast(min(capture_stamp) over held as date) as published_at,
    effective_from,
    coalesce(effective_from, cast(min(capture_stamp) over held as date)) as holds_from,
    min(capture_at) over held as first_at,
    capture_sha256,
    sections,
    terms,
    capture_stamp as updated_at
from named
window held as (partition by game_id, capture_feed, named_version)
qualify capture_stamp = max(capture_stamp) over held
