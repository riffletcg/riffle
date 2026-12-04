-- One row of an export a row, for every export of the owner's collection: a count of one
-- printing in one finish, condition, and language, in one binder. An export is dated by
-- when its file last changed.
select
    capture_stamp,
    capture_sha256,
    name,
    nullif(binder_name, '') as binder,
    lower(nullif(binder_type, '')) as binder_type,
    lower(nullif(set_code, '')) as set_code,
    nullif(collector_number, '') as collector_number,
    case lower(foil) when 'foil' then 'foil' when 'etched' then 'etched' else 'nonfoil' end as finish,
    coalesce(try_cast(quantity as integer), 1) as qty,
    nullif(scryfall_id, '') as scryfall_id,
    try_cast(nullif(purchase_price, '') as decimal(18, 6)) as purchase_price,
    upper(nullif(purchase_price_currency, '')) as purchase_currency,
    lower(nullif(condition, '')) as condition,
    lower(nullif(language, '')) as lang
from {{ source('manabox', 'collection__v1') }}
