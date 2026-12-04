-- The editions of Legion's rules, one for each dated points document.
select * from {{ ref('int_swl__editions') }}
