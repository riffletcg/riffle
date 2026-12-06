{#
    Every name a card a list may hold goes by, and so a list may name it by: its own, and each
    of its faces'. A card folded into another, a token, and an art card are left out.
#}
{% macro card_names(items, faces) %}
select items.game_id, items.item_id, items.name
from {{ items }} as items
where items.merged_into is null and items.collectible
union
select faces.game_id, faces.item_id, faces.name
from {{ faces }} as faces
inner join {{ items }} as items on items.item_id = faces.item_id
where items.merged_into is null and items.collectible
{% endmacro %}
