-- The sets a game's products are released in, each with the count of its cards: the
-- collector numbers among the printings the catalog holds now, each counted once, so a card
-- printed in several languages is one card. A set the catalog holds no printing of has no count.
with counted as (
    select printings.set_id, cast(count(distinct printings.collector_number) as integer) as card_count
    from {{ ref('printings') }} as printings
    inner join {{ ref('products') }} as products on products.product_id = printings.product_id
    where products.merged_into is null and products.retired_at is null
    group by printings.set_id
)

select sets.*, counted.card_count
from ({{ shared('sets') }}) as sets
left join counted on counted.set_id = sets.set_id
