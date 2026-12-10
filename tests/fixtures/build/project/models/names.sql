select name, min(capture_stamp) as first_seen from {{ ref('observed') }} group by name
