-- The results people share now, one a row: those in the reading of the play feed that the
-- store keeps whole. A reading begins with a capture of the feed's first page. Once a run
-- reads the feed to its last page, the store deletes every older page, and a run that
-- stops short leaves its pages after the whole reading, so the oldest reading the store
-- holds is the whole one, and a result withdrawn before it was read is in none of its
-- pages. The readings are found among the build's inputs, so one that holds no rows still
-- counts.
with reading as (
    select
        read.at as began,
        lead(read.at) over (order by read.at) as ended
    from {{ source('build', 'inputs') }} as read
    where read.source = 'consented' and read.feed = 'play'
    qualify row_number() over (order by read.at) = 1
)

select results.*
from {{ ref('stg_consented__match_results__v1') }} as results
inner join reading
    on
        results.capture_at >= reading.began
        and (reading.ended is null or results.capture_at < reading.ended)
