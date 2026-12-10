-- How a grade on one scale reads on another, as curation declares it.
select from_scale, from_grade, to_scale, to_grade, kind, {{ as_of() }} as updated_at
from {{ source('curation', 'condition_mappings') }}
