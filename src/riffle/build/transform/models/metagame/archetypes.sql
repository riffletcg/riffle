-- Each deck list's archetype: the first that curation lists for the event's format whose
-- cards the main deck all holds, or unknown. The method and its version are curation's.
with lists as (
    select
        lists.list_id,
        lists.event_id,
        events.format,
        lists.capture_stamp,
        list(lower(entries.name)) filter (where entries.section = 'main') as cards
    from {{ ref('int_metagame__lists') }} as lists
    inner join {{ ref('events') }} as events on events.event_id = lists.event_id
    left join {{ ref('int_metagame__entries') }} as entries on entries.list_id = lists.list_id
    group by lists.list_id, lists.event_id, events.format, lists.capture_stamp
),

method as (
    select coalesce(min(method), 'signature') as method, coalesce(min(method_version), '1') as method_version
    from {{ source('curation', 'archetypes') }}
    where game_id = 'mtg'
)

select
    lists.list_id,
    lists.event_id,
    coalesce(
        (
            select arg_min(rules.archetype, rules.position)
            from {{ source('curation', 'archetypes') }} as rules
            where rules.game_id = 'mtg'
                and rules.format = lists.format
                and list_has_all(lists.cards, list_transform(rules.cards, lambda card: lower(card)))  -- noqa: RF02
        ),
        'unknown'
    ) as archetype,
    method.method,
    method.method_version,
    'mtg' as game_id,
    lists.capture_stamp as updated_at
from lists
cross join method
