-- One price a row from Scryfall's bulk file, for every capture of it: Scryfall carries
-- TCGplayer's prices in dollars, Cardmarket's in euros, and Cardhoarder's in tickets. The
-- prices are read from the feed the cards' staging model reads, which stages only the cards.
with printings as (
    select capture_stamp, capture_feed, capture_sha256, id as scryfall_id, prices
    from {{ source('scryfall', 'cards__v1') }}
    where prices is not null
)

select
    capture_stamp,
    capture_feed,
    capture_sha256,
    scryfall_id,
    unnest(
        [
            {'vendor': 'tcgplayer', 'finish': 'nonfoil', 'price': prices.usd},
            {'vendor': 'tcgplayer', 'finish': 'foil', 'price': prices.usd_foil},
            {'vendor': 'tcgplayer', 'finish': 'etched', 'price': prices.usd_etched},
            {'vendor': 'cardmarket', 'finish': 'nonfoil', 'price': prices.eur},
            {'vendor': 'cardmarket', 'finish': 'foil', 'price': prices.eur_foil},
            {'vendor': 'cardmarket', 'finish': 'etched', 'price': prices.eur_etched},
            {'vendor': 'cardhoarder', 'finish': 'nonfoil', 'price': prices.tix}
        ],
        recursive := true
    )
from printings
