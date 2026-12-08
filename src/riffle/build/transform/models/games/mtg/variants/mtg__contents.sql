-- What a sealed product holds, a line each. Fixed contents are configuration 0; where a
-- product holds one of several sets of contents, each is a configuration numbered from 1.
with held as (
    select capture_stamp, product_id, contents
    from {{ ref('int_mtg__sealed') }}
    where contents is not null
),

configurations as (
    select
        capture_stamp,
        product_id,
        0 as config,
        contents.card as cards,
        contents.deck as decks,
        contents.other as others,
        contents.pack as packs,
        contents.sealed as boxes
    from held
    union all
    select
        capture_stamp,
        product_id,
        choice.config,
        choice.held.card,
        choice.held.deck,
        choice.held.other,
        choice.held.pack,
        choice.held.sealed
    from (
        select
            capture_stamp,
            product_id,
            -- sqlfluff's DuckDB dialect cannot read a lambda of two parameters.
            -- noqa: disable=PRS,LT01
            unnest(list_transform(
                flatten(list_transform(coalesce(contents.variable, []), lambda variable: variable.configs)),
                lambda held, config: {'config': config, 'held': held}
            )) as choice
            -- noqa: enable=PRS,LT01
        from held
    )
),

listed as (
    select
        capture_stamp,
        product_id,
        config,
        -- noqa: disable=PRS,LT01
        unnest(list_transform(
            list_concat(
                list_transform(coalesce(cards, []), lambda held: {
                    'kind': 'card',
                    'uuid': held.uuid,
                    'name': held.name,
                    'finish': case when held.foil then 'foil' else 'nonfoil' end,
                    'qty': cast(1 as bigint)
                }),
                list_transform(coalesce(decks, []), lambda held: {
                    'kind': 'deck',
                    'uuid': cast(null as varchar),
                    'name': held.name,
                    'finish': cast(null as varchar),
                    'qty': cast(1 as bigint)
                }),
                list_transform(coalesce(packs, []), lambda held: {
                    'kind': 'pack',
                    'uuid': cast(null as varchar),
                    'name': lower(held.set) || ' ' || held.code,
                    'finish': cast(null as varchar),
                    'qty': cast(1 as bigint)
                }),
                list_transform(coalesce(boxes, []), lambda held: {
                    'kind': 'sealed',
                    'uuid': held.uuid,
                    'name': held.name,
                    'finish': cast(null as varchar),
                    'qty': coalesce(held.count, 1)
                }),
                list_transform(coalesce(others, []), lambda held: {
                    'kind': 'other',
                    'uuid': cast(null as varchar),
                    'name': held.name,
                    'finish': cast(null as varchar),
                    'qty': cast(1 as bigint)
                })
            ),
            lambda line, number: {'number': number, 'line': line}
        )) as entry
        -- noqa: enable=PRS,LT01
    from configurations
),

cards as (
    select mtgjson_uuid, any_value(product_id) as product_id
    from {{ ref('int_mtg__mtgjson_cards') }}
    group by all
),

observed as (
    select
        listed.capture_stamp,
        listed.product_id,
        cast(listed.config as smallint) as config,
        cast(listed.entry.number as smallint) as line,
        'mtg' as game_id,
        listed.entry.line.kind as contains_kind,
        case listed.entry.line.kind
            when 'card' then cards.product_id
            when 'sealed' then riffle_id('mtgjson_sealed:' || listed.entry.line.uuid)
        end as contains_id,
        listed.entry.line.name as contains_name,
        listed.entry.line.finish,
        cast(listed.entry.line.qty as integer) as qty
    from listed
    left join cards on cards.mtgjson_uuid = listed.entry.line.uuid
)

{{ seen('observed', ['product_id', 'config', 'line'], ref('int_mtg__mtgjson_days')) }}
