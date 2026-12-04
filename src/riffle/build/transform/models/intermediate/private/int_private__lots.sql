-- How many copies of each lot each export of the owner's collection held. A card is one
-- printing in one finish, condition, and language, and a lot is a card in one binder; a lot
-- an export does not hold has none in it. Exports are numbered from the first, by when each
-- file changed.
with exports as (
    select capture_stamp, capture_sha256, row_number() over (order by capture_stamp) as export
    from (select distinct capture_stamp, capture_sha256 from {{ ref('stg_manabox__collection__v1') }})
),

copies as (
    select
        *,
        concat_ws(
            '|', coalesce(scryfall_id, concat_ws('/', set_code, collector_number, name)), finish,
            coalesce(condition, 'und'), coalesce(lang, 'und')
        ) as card
    from {{ ref('stg_manabox__collection__v1') }}
),

held as (
    select
        capture_stamp,
        card || '|' || coalesce(binder, '') as lot,
        any_value(card) as card,
        any_value(name) as name,
        any_value(scryfall_id) as scryfall_id,
        any_value(set_code) as set_code,
        any_value(collector_number) as collector_number,
        any_value(finish) as finish,
        any_value(condition) as condition,
        any_value(lang) as lang,
        any_value(binder) as binder,
        any_value(binder_type) as binder_type,
        max(purchase_price) as purchase_price,
        max(purchase_currency) as purchase_currency,
        sum(qty) as qty
    from copies
    group by capture_stamp, lot
),

lots as (
    select lot, arg_max(columns(* exclude (lot, capture_stamp, qty)), capture_stamp)
    from held
    group by lot
)

select
    exports.export,
    exports.capture_stamp,
    exports.capture_sha256,
    lots.*,
    coalesce(held.qty, 0) as qty,
    coalesce(held.qty, 0) - coalesce(lag(coalesce(held.qty, 0)) over (partition by lots.lot order by exports.export), 0)
        as change
from exports
cross join lots
left join held on held.lot = lots.lot and held.capture_stamp = exports.capture_stamp
