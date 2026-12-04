-- One printing a row for every capture that held it, with its Riffle ids. A row that lacks
-- what names it has no id and is left out; the staging model's tests count those.
select
    {{ mtg_id('scryfall', 'printing.scryfall_id') }} as product_id,
    {{ mtg_id('scryfall_oracle', 'printing.scryfall_oracle_id') }} as item_id,
    {{ mtg_id('scryfall_set', 'printing.scryfall_set_id') }} as set_id,
    {{ mtg_id('scryfall_illustration', 'printing.scryfall_illustration_id') }} as illustration_id,
    printing.layout = 'reversible_card' and len(coalesce(printing.faces, [])) > 0 as reversible,
    printing.*
from {{ ref('stg_scryfall__cards__v1') }} as printing
where printing.scryfall_id is not null
    and printing.scryfall_oracle_id is not null
    and printing.scryfall_set_id is not null
    and printing.name is not null
    and printing.lang is not null
    and printing.layout is not null
    and printing.collector_number is not null
    and printing.set_code is not null
    and printing.set_name is not null
