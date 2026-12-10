-- How well other sources' ids were matched to Magic's rows: of the ids each source lists
-- in its newest captures, how many the external ids hold, how many more than one row
-- claims, and how many no row claims.
with newest as (
    select 'tcgplayer' as source, tcgplayer_id as external_id
    from {{ ref('stg_tcgcsv__products__v1') }}
    -- TCGplayer's category 1 is Magic.
    where category_id = 1
    qualify capture_stamp = max(capture_stamp) over (partition by capture_feed)
    union
    select 'cardmarket' as source, cardmarket_id as external_id
    from {{ ref('stg_cardmarket__products__v1') }}
    -- Cardmarket's game 1 is Magic, and a product list is named by its game.
    where capture_feed like '%/1'
    qualify capture_stamp = max(capture_stamp) over (partition by capture_feed)
    union
    select 'mtgjson' as source, mtgjson_uuid as external_id
    from {{ ref('int_mtg__mtgjson_cards') }}
    qualify capture_stamp = max(capture_stamp) over ()
),

ambiguous as (
    select distinct source, external_id
    from {{ ref('int_mtg__ambiguous') }}
    qualify capture_stamp = max(capture_stamp) over (partition by feed)
)

select
    newest.source,
    count(*) as ids,
    count(matched.external_id) as matched,
    count(*) - count(matched.external_id) - count(ambiguous.external_id) as unmatched,
    count(ambiguous.external_id) as ambiguous
from newest
left join {{ ref('mtg__external_ids') }} as matched
    on matched.source = newest.source and matched.external_id = newest.external_id
left join ambiguous
    on ambiguous.source = newest.source and ambiguous.external_id = newest.external_id
        and matched.external_id is null
where newest.external_id is not null
group by newest.source
