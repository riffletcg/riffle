-- What a pack of a model is made of. A model has one or more variants, numbered from 1 in
-- MTGJSON's order, each drawn as often as its weight says; a variant takes a count of
-- cards from each of its sheets.
with variants as (
    select
        capture_stamp,
        product_id,
        -- sqlfluff's DuckDB dialect cannot read a lambda of two parameters.
        -- noqa: disable=PRS,LT01
        unnest(list_transform(variants, lambda held, number: {'number': number, 'held': held})) as variant
        -- noqa: enable=PRS,LT01
    from {{ ref('int_mtg__boosters') }}
),

slots as (
    select
        capture_stamp,
        product_id,
        variant.number as variant,
        variant.held.weight as variant_weight,
        unnest(map_entries(variant.held.contents)) as slot
    from variants
),

observed as (
    select
        capture_stamp,
        product_id,
        cast(variant as integer) as variant,
        slot.key as sheet,
        'mtg' as game_id,
        cast(slot.value as integer) as count,
        cast(variant_weight as integer) as variant_weight
    from slots
)

{{ seen('observed', ['product_id', 'variant', 'sheet'], ref('int_mtg__mtgjson_days')) }}
