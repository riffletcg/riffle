-- Every name an item goes by, in each language, with the form the core compares it in and
-- where the name is from: the item's own, a translation, or a printing. A qualifier tells
-- items of one name apart, as a list line's qualifier does.
select item_id, lang, name, folded, qualifier, "from", game_id, updated_at
from {{ ref('int_search__names') }}
