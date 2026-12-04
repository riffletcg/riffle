-- Each sealed product of Magic's, as MTGJSON describes it.
with observed as (
    select
        capture_stamp,
        product_id,
        'mtg' as game_id,
        coalesce(category, 'unknown') as sealed_type,
        cast(card_count as integer) as card_count,
        {{ compact("{'subtype': subtype}") }} as extra
    from {{ ref('int_mtg__sealed') }}
)

{{ seen('observed', ['product_id'], ref('int_mtg__mtgjson_days')) }}
