-- A Flesh and Blood card as a card: its type line and its rules text.
with observed as (
    select
        capture_stamp,
        item_id,
        'fab' as game_id,
        type_line,
        rules_text,
        cast(null as varchar) as spoken_text,
        {{ compact("{'keywords': keywords, 'played_horizontally': played_horizontally}") }} as extra
    from {{ ref('int_fab__cards') }}
)

{{ seen('observed', ['item_id'], ref('int_fab__days')) }}
