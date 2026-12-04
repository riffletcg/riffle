-- Each grade of each condition scale, best first, as curation declares them.
select scale, grade, rank, label, description, {{ as_of() }} as updated_at
from {{ source('curation', 'conditions') }}
