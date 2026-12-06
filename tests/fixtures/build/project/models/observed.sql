select name, cents, capture_stamp from {{ source('example', 'prices__v2') }}
union all
select name, units * 100 as cents, capture_stamp from {{ source('example', 'prices__v1') }}
