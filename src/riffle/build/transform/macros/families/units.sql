{#
    What every game of units shares. Its costs, options, and profiles belong to a dated
    edition of its rules, which a publisher's points document names; a game's models call
    these so that editions and costs are made one way.
#}

{#
    The rows of `relation`, a feed's rows by capture, as they stood at each stamp of `days`:
    those of the newest capture made by then. A game whose catalog comes in several files
    reads each file as it stood when any of them changed, since an unchanged file is not
    captured again.
#}
{% macro in_force(relation, days) %}
select days.capture_stamp, held.* exclude (capture_stamp)
from {{ days }} as days
inner join {{ relation }} as held
    on held.capture_stamp = (
        select max(kept.capture_stamp) from {{ relation }} as kept where kept.capture_stamp <= days.capture_stamp
    )
{% endmacro %}

{#
    The editions of a game's rules, one for each dated document of `documents`, which has
    `capture_at`, `document` (the day it holds from), and `title`. An edition holds until
    the next one does, and was learned when the first capture that held it was made.
#}
{% macro rules_editions(documents, game, scheme, kind='points_update') %}
select
    riffle_id('{{ scheme }}:' || cast(document as varchar)) as edition_id,
    '{{ game }}' as game_id,
    '{{ kind }}' as kind,
    any_value(title) as name,
    document as valid_from,
    lead(document) over (order by document) as valid_to,
    'announced' as valid_from_basis,
    cast(null as varchar) as document_id,
    min(capture_at) as recorded_at,
    min(capture_at) as updated_at
from {{ documents }}
group by document
{% endmacro %}

{#
    Costs as their history: a row for each time a cost was learned or corrected. `observed`
    has, for every capture that held a cost, `capture_stamp`, `capture_at`, and the columns
    of costs. A correction is a new row with a later `recorded_at`; a capture that says what
    the one before said adds nothing.
#}
{% macro costs_history(observed) %}
{%- set key = ['item_id', 'context_id', 'edition_id', 'cost_type', 'models_min'] -%}
select {{ key | join(', ') }}, recorded_at, game_id, models_max, amount, recorded_at as updated_at
from ({{ runs(observed, key, ['game_id', 'models_max', 'amount']) }})
{% endmacro %}
