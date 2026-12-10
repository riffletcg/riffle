-- How one Magic card stands to another, as Scryfall lists the parts of each: a card and
-- the token it makes, and the two halves of a meld and the card they make together.
with listed as (
    select capture_stamp, item_id, unnest(parts) as part
    from {{ ref('int_mtg__printings') }}
),

named as (
    select distinct capture_stamp, scryfall_id, item_id
    from {{ ref('int_mtg__printings') }}
),

observed as (
    select distinct
        listed.capture_stamp,
        listed.item_id,
        named.item_id as related_id,
        listed.part.component as relation,
        'mtg' as game_id,
        'scryfall' as source
    from listed
    inner join named on named.capture_stamp = listed.capture_stamp and named.scryfall_id = listed.part.id
    where listed.part.component in ('token', 'meld_part', 'meld_result')
        and named.item_id <> listed.item_id
)

{{ seen('observed', ['item_id', 'related_id', 'relation'], ref('int_mtg__days')) }}
