-- Each piece of Flesh and Blood art, named by the card id and art variation it is printed
-- with, with who made it and the first printing to carry it: the one released first, and
-- of those the one first by its id.
with observed as (
    select
        printing.capture_stamp,
        printing.illustration_id,
        'fab' as game_id,
        list_sort(list_distinct(flatten(list(printing.artists)))) as artists,
        arg_min(printing.product_id, (coalesce(products.released_at, date '9999-12-31'), printing.product_seed))
            as first_product_id
    from {{ ref('int_fab__printings') }} as printing
    left join {{ ref('fab__products') }} as products on products.product_id = printing.product_id
    where printing.illustration_id is not null and printing.product_id is not null
    group by printing.capture_stamp, printing.illustration_id
)

{{ seen('observed', ['illustration_id'], ref('int_fab__days')) }}
