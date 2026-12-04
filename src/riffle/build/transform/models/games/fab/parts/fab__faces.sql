-- The one side of a Flesh and Blood card the data set gives a card, numbered 0.
with observed as (
    select
        capture_stamp,
        item_id,
        cast(0 as smallint) as face,
        'fab' as game_id,
        name,
        type_line,
        rules_text,
        cost,
        cast(null as varchar) as spoken_text,
        {{ compact("{'pitch': pitch, 'power': power, 'defense': defense, 'life': life, 'intellect': intellect}") }}
            as extra
    from {{ ref('int_fab__cards') }}
)

{{ seen('observed', ['item_id', 'face'], ref('int_fab__days')) }}
