-- Each event in each span of days the metagame is counted over: the days back from the day
-- the build was made, in UTC, that day included, or every event for a span of 0. Every span
-- ends on the same day, so counts added over sources cover the same days, and a source that
-- has stopped publishing shows no old events as recent. A span is one source's, so an
-- aggregate made over it reads that source's rows alone and a release can gate the
-- aggregate's rows by their source, as it gates the events.
with built as (
    select cast(created as date) as until from {{ source('build', 'run') }}
),

spans as (
    select game_id, source, format, min(date) as oldest
    from {{ ref('events') }}
    group by game_id, source, format
),

bounds as (
    select
        spans.game_id,
        spans.source,
        spans.format,
        cast(days.days as smallint) as days,
        case when days.days = 0 then spans.oldest else built.until - (days.days - 1) end as since,
        built.until
    from spans
    cross join built
    cross join (select unnest({{ var('metagame_spans') }}) as days) as days
)

select bounds.*, events.event_id, events.date
from bounds
inner join {{ ref('events') }} as events
    on events.game_id = bounds.game_id
        and events.source = bounds.source
        and events.format = bounds.format
        and events.date >= bounds.since
        and events.date <= bounds.until
