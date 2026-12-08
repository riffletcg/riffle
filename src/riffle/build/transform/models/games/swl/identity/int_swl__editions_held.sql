-- The editions of Legion's rules each state of its catalog knows: those of the points file
-- as it stood then.
with held as (
    {{ in_force(ref('stg_legion__points__v1'), ref('int_swl__days')) }}
)

select distinct capture_stamp, {{ edition_id('swl', 'document') }} as edition_id
from held
