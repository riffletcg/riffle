-- Consistency: the lines of each transaction of the owner's books balance in copies, so every
-- copy that comes into his inventory comes from an account and every copy that leaves goes to one.
{{ config(meta={'gate': 'ledger_unbalanced'}) }}
select transaction_id, sum(qty) as copies
from {{ ref('ledger_entries') }}
group by transaction_id
having sum(qty) <> 0
