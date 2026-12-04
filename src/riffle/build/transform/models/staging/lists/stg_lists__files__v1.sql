-- One version of one of the owner's list files a row: its name, when it changed, and its text.
select capture_stamp, capture_sha256, name, text
from {{ source('lists', 'files__v1') }}
