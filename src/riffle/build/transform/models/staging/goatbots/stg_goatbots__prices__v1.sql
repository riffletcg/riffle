-- One GoatBots price a row, in tickets, for every day of every capture: a card's price that
-- day by its Magic Online id. A day's file and a year's archive may both hold one day.
select
    capture_stamp,
    capture_feed,
    capture_sha256,
    day,
    unnest(map_keys(prices)) as mtgo_id,
    unnest(map_values(prices)) as price
from {{ source('goatbots', 'prices__v1') }}
