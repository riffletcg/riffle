-- One shared version of a list a row, as its lines, from every capture of the lists
-- feed's pages. Each reading reads the feed whole, so a row is in each capture that read
-- it; the reading a build reads is chosen downstream.
select
    capture_feed,
    capture_at,
    contributor,
    text_version,
    schema_version,
    cast(shared_at as timestamptz) as shared_at,
    fields.game_id,
    fields.kind as list_kind,
    fields.format,
    fields.entries
from {{ source('consented', 'lists__v1') }}
where kind = 'list'
