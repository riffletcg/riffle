-- The accounts of the owner's books: his inventory of copies, the people he got copies from
-- or gave them to when an export does not say who, and what he started with.
select
    riffle_id('owner_account:' || type) as account_id,
    {{ owner_space() }} as space_id,
    name,
    type,
    cast(null as varchar) as currency
from (
    values
        ('inventory', 'Inventory'),
        ('unknown_source', 'Unknown counterparty'),
        ('equity', 'Opening balance')
) as accounts (type, name)
