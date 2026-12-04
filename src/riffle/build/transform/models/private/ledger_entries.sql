-- The lines of each transaction, which balance in copies: one line for each lot whose count
-- changed, against the inventory account, and one line against the counterparty for the
-- card's net change. A price the export gives is the cost of a copy acquired; an amount no
-- export gives is unknown and empty. A copy moved between binders keeps the day it was acquired.
with lines as (
    select
        transaction_id,
        1 as part,
        lot,
        riffle_id('owner_account:inventory') as account_id,
        cast(case when acquired then purchase_price * change end as decimal(18, 6)) as amount,
        coalesce(purchase_currency, '{{ var("home_currency") }}') as currency,
        riffle_id('owner_holding:' || lot) as holding_id,
        change as qty,
        case when acquired then purchase_price end as unit_cost,
        case when acquired and purchase_price is not null then purchase_currency end as cost_currency,
        case when acquired then cast(capture_stamp as date) end as acquired_on
    from (select *, change > 0 and kind <> 'transfer' as acquired from {{ ref('int_private__changes') }})
    union all
    select distinct on (transaction_id)
        transaction_id,
        2 as part,
        '' as lot,
        riffle_id('owner_account:' || case kind when 'opening_balance' then 'equity' else 'unknown_source' end),
        cast(null as decimal(18, 6)),
        '{{ var("home_currency") }}',
        cast(null as varchar),
        -net,
        cast(null as decimal(18, 6)),
        cast(null as varchar),
        cast(null as date)
    from {{ ref('int_private__changes') }}
    where net <> 0
)

select
    transaction_id,
    cast(row_number() over (partition by transaction_id order by part, lot) as smallint) as line,
    account_id,
    amount,
    currency,
    holding_id,
    cast(qty as integer) as qty,
    unit_cost,
    cost_currency,
    acquired_on,
    cast(null as decimal(18, 6)) as basis_home,
    cast(null as varchar) as home_currency,
    cast(null as decimal(18, 8)) as rate,
    cast(null as varchar) as rate_source,
    cast(null as date) as rate_date
from lines
