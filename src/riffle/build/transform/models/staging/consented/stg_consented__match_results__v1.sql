-- One shared result a row: what one player recorded at a table, without the table, the
-- other players, or when it was played, from every capture of the play feed's pages. Each
-- reading reads the feed whole, so a row is in each capture that read it; the reading a
-- build reads is chosen downstream.
select
    capture_feed,
    capture_at,
    contributor,
    text_version,
    schema_version,
    cast(shared_at as timestamptz) as shared_at,
    fields.game_id,
    fields.kind as table_kind,
    fields.seats,
    fields.result,
    fields.games_won,
    fields.games_lost
from {{ source('consented', 'match_results__v1') }}
where kind = 'match_result'
