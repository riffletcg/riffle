-- Riffle's own tags, as curation gives them.
select tag, kind, 'riffle' as source, game_id, name, parent_tag, description, {{ as_of() }} as updated_at
from {{ source('curation', 'tags') }}
