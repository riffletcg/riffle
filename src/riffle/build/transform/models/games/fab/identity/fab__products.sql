-- What a person can own of Flesh and Blood: each printing, which is paper. A printing came
-- out when its set's edition did.
with released as (
    select set_code, edition_code, min(released_at) as released_at
    from {{ ref('stg_fabcube__sets__v1') }}
    group by all
),

observed as (
    select
        printing.capture_stamp,
        printing.product_id,
        'fab' as game_id,
        'printing' as product_type,
        printing.set_id,
        any_value(printing.name) as name,
        ['paper'] as markets,
        min(released.released_at) as released_at,
        cast(null as varchar) as merged_into
    from {{ ref('int_fab__printings') }} as printing
    left join released
        on released.set_code = printing.set_code and released.edition_code = printing.edition_code
    where printing.product_id is not null
    group by printing.capture_stamp, printing.product_id, printing.set_id
)

{{ seen('observed', ['product_id'], ref('int_fab__days')) }}
