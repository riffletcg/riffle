-- The stamp of every capture of any of Legion's four files: each is a state of its catalog.
select capture_stamp from {{ ref('stg_legion__units__v1') }}
union
select capture_stamp from {{ ref('stg_legion__upgrades__v1') }}
union
select capture_stamp from {{ ref('stg_legion__points__v1') }}
union
select capture_stamp from {{ ref('stg_legion__kits__v1') }}
