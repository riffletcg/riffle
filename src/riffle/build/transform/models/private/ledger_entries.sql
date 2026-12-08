-- The lines of each transaction, as the core's ledger keeps them (core/contracts/sync): one
-- line for each lot whose count changed, against the inventory account, and one line that
-- names only the counterparty's account. A price the export gives is what each copy
-- acquired cost, and a copy moved between binders keeps the day it was acquired. Money no
-- export gives is unknown and empty, never zero, so a transaction states money only when
-- every one of its lots' lines does; the counterparty then takes the other side in each
-- currency, and the transaction sums to zero. An amount in the home currency is its own basis
-- in it, at a rate of one on the transaction's day; any other waits for a rate.
with lots as (
    select
        transaction_id,
        kind,
        lot,
        net,
        change,
        cast(case when acquired then purchase_price * change end as decimal(18, 6)) as cost,
        coalesce(purchase_currency, '{{ var("home_currency") }}') as cost_currency,
        case when acquired then cast(capture_stamp as date) end as acquired_on,
        cast(capture_stamp as date) as day
    from (select *, change > 0 and kind <> 'transfer' as acquired from {{ ref('int_private__changes') }})
),

held as (
    select
        transaction_id,
        1 as part,
        lot as sort,
        riffle_id('owner_account:inventory') as account_id,
        case when priced then cost end as amount,
        case when priced then cost_currency end as currency,
        riffle_id('owner_holding:' || lot) as holding_id,
        change as qty,
        acquired_on,
        day,
        kind,
        net
    from (select *, bool_and(cost is not null) over (partition by transaction_id) as priced from lots)
),

lines as (
    select transaction_id, part, sort, account_id, amount, currency, holding_id, qty, acquired_on, day
    from held
    union all
    select
        transaction_id,
        2 as part,
        coalesce(currency, '') as sort,
        riffle_id('owner_account:' || case kind when 'opening_balance' then 'equity' else 'unknown_source' end),
        cast(-sum(amount) as decimal(18, 6)),
        currency,
        cast(null as varchar),
        cast(null as integer),
        cast(null as date),
        day
    from held
    where net <> 0
    group by transaction_id, kind, currency, day
),

home as (
    select *, currency = '{{ var("home_currency") }}' and amount is not null as at_home from lines
)

select
    transaction_id,
    cast(row_number() over (partition by transaction_id order by part, sort) as smallint) as line,
    account_id,
    amount,
    currency,
    holding_id,
    cast(qty as integer) as qty,
    acquired_on,
    cast(null as varchar) as acquired_in,
    case when at_home then amount end as basis_home,
    case when at_home then currency end as home_currency,
    cast(case when at_home then 1 end as decimal(20, 8)) as rate,
    case when at_home then 'same currency' end as rate_source,
    case when at_home then day end as rate_date
from home
