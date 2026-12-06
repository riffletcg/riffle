-- Each pack model MTGJSON gives a set, with the sealed product it is the model of: the
-- booster pack of that set whose one content is a pack of that model.
with models as (
    select capture_stamp, lower(set_code) as set_code, unnest(map_entries(boosters)) as model
    from {{ ref('stg_mtgjson__sets__v1') }}
    where boosters is not null
),

packs as (
    select capture_stamp, product_id, set_code, contents.pack[1].code as model
    from {{ ref('int_mtg__sealed') }}
    where category = 'booster_pack'
        and len(contents.pack) = 1
        and lower(contents.pack[1].set) = set_code
)

select
    models.capture_stamp,
    packs.product_id,
    models.model.value.boosters as variants,
    models.model.value.sheets as sheets
from models
inner join packs
    on packs.capture_stamp = models.capture_stamp
        and packs.set_code = models.set_code
        and packs.model = models.model.key
