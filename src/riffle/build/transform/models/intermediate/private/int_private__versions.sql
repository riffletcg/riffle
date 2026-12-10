-- Every version of each of the owner's list files, numbered from the first by when the file
-- changed, with the title the version gives.
select
    files.name,
    files.capture_stamp,
    cast(row_number() over (partition by files.name order by files.capture_stamp) as integer) as version,
    (
        select any_value(lines.title)
        from {{ ref('int_private__lines') }} as lines
        where lines.name = files.name and lines.capture_stamp = files.capture_stamp
    ) as title
from {{ ref('stg_lists__files__v1') }} as files
