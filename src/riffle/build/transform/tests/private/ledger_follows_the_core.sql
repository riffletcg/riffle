-- Consistency: every transaction of the owner's books holds to the core's ledger rule, as an
-- app or the service would check it: each line is well formed, and money is stated on every
-- line or on none, and sums to zero in each currency.
{{ config(meta={'gate': 'ledger_refused'}) }}
select transaction_id, code, path
from {{ ref('int_private__refused') }}
