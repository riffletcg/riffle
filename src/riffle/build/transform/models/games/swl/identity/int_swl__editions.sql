-- The editions of Legion's rules, one for each dated points document.
with documents as (
    select capture_at, document, title from {{ ref('stg_legion__points__v1') }}
)

{{ rules_editions('documents', 'swl', 'swl_edition') }}
