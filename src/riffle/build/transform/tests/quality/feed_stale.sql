-- Timeliness: the newest capture of each feed the build read is no older than the feed has
-- ever gone between two captures. A feed with one capture has no such gap yet, and passes.
-- The build goes on with the captures it has.
{{ config(meta={'gate': 'feed_stale'}) }}
with gaps as (
    select
        source,
        feed,
        stamp,
        stamp - lag(stamp) over (partition by source, feed order by stamp) as gap
    from (select distinct source, feed, stamp from {{ source('build', 'inputs') }})
)

select gaps.source, gaps.feed, max(gaps.stamp) as newest, max(gaps.gap) as longest_gap
from gaps
cross join {{ source('build', 'run') }} as run
group by gaps.source, gaps.feed, run.created
having run.created - max(gaps.stamp) > max(gaps.gap)
