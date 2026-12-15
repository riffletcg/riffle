-- The games people share now: those in the newest capture of the consented feed. Each
-- capture reads the feed whole, and the service deletes the rows of anyone who stops sharing,
-- so a game missing from the newest capture was withdrawn and is not built from again. The
-- newest capture is found among the build's inputs, so one that holds no games still counts.
select games.*
from {{ ref('stg_consented__games__v1') }} as games
where
    games.capture_stamp = (
        select max(read.stamp)
        from {{ source('build', 'inputs') }} as read
        where read.source = 'consented' and read.feed = 'games'
    )
