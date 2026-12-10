-- What changed between one export of the owner's collection and the one before, a card at
-- a time: the change to each of its lots, and the kind of transaction the changes make. The
-- first export opens the books. After it, a card with more copies was acquired and one with
-- fewer was disposed of, from or to someone the export does not name; a card whose copies
-- only moved between binders was transferred.
--
-- A card that gained copies, every one with its price, and lost others the same day would
-- lose that price in one transaction whose other lines have none. It is split in two, both
-- marked inferred: the copies lost and as many of those gained, the oldest lots' first, as
-- the gains rule takes them, moved; the rest of those gained bought, with their price.
with changed as (
    select
        *,
        sum(change) over by_card as card_net,
        -sum(least(change, 0)) over by_card as lost,
        bool_and(change < 0 or purchase_price is not null) over by_card as gains_priced,
        -- The copies gained in the card's older lots, which are matched to its losses first.
        coalesce(
            sum(greatest(change, 0)) over (
                partition by export, card order by first_held, lot rows between unbounded preceding and 1 preceding
            ),
            0
        ) as gained_before
    from {{ ref('int_private__lots') }}
    where change <> 0
    window by_card as (partition by export, card)
),

marked as (
    select
        *,
        export > 1 and card_net > 0 and lost > 0 and gains_priced as inferred,
        case when change < 0 then change else least(change, greatest(lost - gained_before, 0)) end as moved
    from changed
),

halves as (
    select *, 'moved' as half, moved as part from marked where inferred
    union all
    select *, 'bought' as half, change - moved as part from marked where inferred
    union all
    select *, '' as half, change as part from marked where not inferred
)

select
    * exclude (change, card_net, lost, gains_priced, gained_before, moved, half, part),
    part as change,
    riffle_id(
        'owner_transaction:' || capture_sha256 || '|' || card || case when inferred then '|' || half else '' end
    ) as transaction_id,
    case
        when export = 1 then 'opening_balance'
        when half = 'moved' then 'transfer'
        when half = 'bought' then 'acquire'
        when card_net > 0 then 'acquire'
        when card_net < 0 then 'dispose'
        else 'transfer'
    end as kind,
    case when half = 'moved' then 0 else card_net end as net
from halves
where part <> 0
