-- What a person can own of Magic: each printing of a card, by Scryfall's id for it, and
-- each sealed product, by MTGJSON's. A printing exists in each market Scryfall says it is
-- played in; a sealed product is paper.
with printed as (
    select
        printing.capture_stamp,
        printing.product_id,
        'mtg' as game_id,
        'printing' as product_type,
        printing.set_id,
        printing.name,
        list_filter(game.markets, lambda market: list_contains(printing.games, market)) as markets,  -- noqa: RF02
        printing.released_at,
        {{ mtg_id('scryfall', 'merged.survivor_id') }} as merged_into
    from {{ ref('int_mtg__printings') }} as printing
    cross join (select markets from {{ source('curation', 'games') }} where game_id = 'mtg') as game
    left join {{ ref('int_mtg__merges') }} as merged
        on merged.scheme = 'scryfall' and merged.retired_id = printing.scryfall_id
),

sealed as (
    select
        capture_stamp,
        product_id,
        'mtg' as game_id,
        'sealed' as product_type,
        set_id,
        name,
        ['paper'] as markets,
        released_at,
        cast(null as varchar) as merged_into
    from {{ ref('int_mtg__sealed') }}
),

printings as (
    {{ seen('printed', ['product_id'], ref('int_mtg__days')) }}
),

boxes as (
    {{ seen('sealed', ['product_id'], ref('int_mtg__mtgjson_days')) }}
)

-- A row folded into another stands for it from then on; it is not retired.
select * replace (case when merged_into is null then retired_at end as retired_at)
from printings
union all by name
select * from boxes
