-- Every English printing of the served catalog a list line may pin, by its set and number.
select distinct printings.product_id, printings.item_id, sets.code as set_code, printings.collector_number
from {{ source('served_catalog', 'printings') }} as printings
inner join {{ source('served_catalog', 'products') }} as products on products.product_id = printings.product_id
inner join {{ source('served_catalog', 'sets') }} as sets on sets.set_id = products.set_id
where printings.game_id = 'mtg' and printings.lang = 'en' and printings.collector_number is not null
order by printings.product_id
