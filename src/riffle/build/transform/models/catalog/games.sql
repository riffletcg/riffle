-- The games, as their curation files declare them.
select game_id, name, components, markets, finishes, {{ as_of() }} as updated_at
from {{ source('curation', 'games') }}
