-- What changed between one export of the owner's collection and the one before, a card at
-- a time: the change to each of its lots, and the kind of transaction the changes make. The
-- first export opens the books. After it, a card with more copies was acquired and one with
-- fewer was disposed of, from or to someone the export does not name; a card whose copies
-- only moved between binders was transferred.
select
    *,
    riffle_id('owner_transaction:' || capture_sha256 || '|' || card) as transaction_id,
    case
        when export = 1 then 'opening_balance'
        when sum(change) over by_card > 0 then 'acquire'
        when sum(change) over by_card < 0 then 'dispose'
        else 'transfer'
    end as kind,
    sum(change) over by_card as net
from {{ ref('int_private__lots') }}
where change <> 0
window by_card as (partition by export, card)
