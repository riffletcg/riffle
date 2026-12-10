-- The currencies a price can be in, as curation declares them.
select currency, name, kind, game_id, {{ as_of() }} as updated_at
from {{ source('curation', 'currencies') }}
