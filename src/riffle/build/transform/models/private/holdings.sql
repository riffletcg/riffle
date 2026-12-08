-- The lots of the owner's collection: one printing in one finish, condition, and language,
-- in one binder, from the first export that held it until the first that held none of it.
-- How many a lot holds is the sum of its inventory entries in the ledger. A copy whose
-- printing the served catalog does not know has no product, and its note names it as the
-- export did.
with seen as (
    select
        lot,
        min(capture_stamp) filter (where qty > 0) as created_at,
        -- A lot the newest export holds none of was emptied by the last change to it.
        case when arg_max(qty, export) = 0 then max(capture_stamp) filter (where change < 0) end as emptied_at
    from {{ ref('int_private__lots') }}
    group by lot
),

lots as (
    select distinct on (lot) lot, name, set_code, collector_number, finish, condition, lang, binder
    from {{ ref('int_private__lots') }}
)

select
    riffle_id('owner_holding:' || lots.lot) as holding_id,
    {{ owner_space() }} as space_id,
    products.product_id,
    'paper' as market,
    lots.finish,
    lots.lang,
    'manabox' as condition_scale,
    lots.condition,
    cast(null as varchar) as grader,
    cast(null as varchar) as grade,
    cast(null as varchar) as cert,
    cast(null as varchar) as serial,
    false as proxy,
    cast(null as boolean) as signed,
    cast(null as boolean) as altered,
    cast(null as boolean) as misprint,
    case when lots.binder is not null then riffle_id('owner_location:' || lots.binder) end as location_id,
    cast(null as varchar) as lent_to,
    cast(null as timestamp) as lent_at,
    case when products.product_id is null
            then concat_ws(' ', lots.name, upper(lots.set_code), lots.collector_number)
    end as note,
    'import' as source,
    seen.created_at,
    seen.emptied_at
from lots
inner join seen on seen.lot = lots.lot
left join {{ ref('int_private__products') }} as products on products.lot = lots.lot
