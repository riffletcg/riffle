# `collection.csv` and `scan-trace.csv`, version 0

Status: draft. These are the two files the scanner can export. Version 0 covers the first test builds, which scan Flesh and Blood cards, and read a Magic index's printings. A later version may add columns; it will not change the meaning of a column listed here.

## The format of both files

Both files are comma-separated values in the form RFC 4180 describes, with these choices made where the RFC leaves one open.

- The text is UTF-8 with no byte-order mark.
- The first record is a header holding the column names below, in this order.
- A field is wrapped in double quotes when its value holds a comma, a double quote, a line feed, or a carriage return. A double quote inside a quoted field is written twice. No other field is quoted.
- Every record, the last one included, ends with a single line feed. RFC 4180 names the carriage return and line feed pair; the scanner writes a lone line feed, as the fixtures do. A reader should accept either ending.
- An optional value that is missing is an empty field. No placeholder word stands in for it.

## `collection.csv`: one row per lot

A lot is one or more copies of the same printing in the same finish, condition, and language. Two scans join the same lot when every column except `lot_id`, `frame`, `border`, `promo`, `quantity`, `first_saved`, and `last_changed` is equal. A missing value equals only another missing value. The frame, border, and promo follow from a printing's set and number, so they describe a printing and never tell two apart: a copy typed by hand without them joins the lot of a copy scanned with them.

| Column | Required | Meaning |
|---|---|---|
| `lot_id` | yes | A version 7 UUID (RFC 9562) made on the phone when the lot is first saved, in lowercase. It never changes, so a file can be read twice without counting a lot twice. A reader takes any valid UUID, of any version, as written by another tool, and keeps it in lowercase with hyphens; it reads nothing else from the id. |
| `game` | yes | The game of the index the printing came from: `fab`, or `mtg` for Magic. |
| `card_id` | for `fab` | The publisher's identifier for the card, as printed. Editions of one card share it. Empty for Magic, which prints none. |
| `name` | yes | The card's name as printed, for a person reading the file. |
| `set_code` | yes | The set's code as printed. |
| `edition` | for `fab` | The edition, such as `alpha`, `unlimited`, or `first`. A set printed in one edition has `none`. Empty for Magic, which prints none. |
| `collector_number` | no | The collector number as printed, for a card that has one. |
| `art_variation` | no | The art or frame variant, for a printing that has several (extended art, for example). Empty for the normal art. |
| `pitch` | no | The pitch value, `1`, `2`, or `3`, for a card printed at more than one pitch. |
| `frame` | no | The frame's design, as Scryfall names it, such as `1993`, `2015`, or `future`, for a Magic printing whose index or release gives one. |
| `border` | no | The border's colour, as Scryfall names it, such as `black`, `white`, or `borderless`, for a Magic printing whose index or release gives one. |
| `promo` | no | `yes` for a promo and `no` for a printing that is not one, for a Magic printing whose index or release says which. |
| `finish` | yes | `normal`, `rainbow-foil`, or `cold-foil` for Flesh and Blood, and `normal`, `foil`, or `etched` for Magic. A finish outside these lists gets a value of its own. It is never reduced to a yes-or-no foil column. |
| `language` | yes | An IETF language tag, such as `en`. |
| `condition` | no | `NM`, `LP`, `MP`, `HP`, or `DMG`, when the person set one. |
| `quantity` | yes | The number of copies: a whole number, 1 or more. A reader leaves out a row of 0, which holds nothing, and counts it; a negative number is an error. |
| `first_saved` | yes | When the lot was first saved: an RFC 3339 time with the phone's offset from UTC at that moment. |
| `last_changed` | yes | When a copy last joined or left the lot, in the same form. |

The file identifies a printing by what is printed on the card. It carries no identifier of Riffle's own for a card or a printing.

The core reads the file back with `read_collection`, which gives each row as the lot it was written from, reads a file with no `frame`, `border`, or `promo` column as one whose printings have none, leaves out and counts the rows of 0 copies (`skipped_empty`), and refuses a row with any other value this table does not allow, line by line, with the codes `collection.*` in `core/contracts/results/codes.json`. `match_collection` then matches the rows of one game to a release's printings, as a list's lines are matched.

## `scan-trace.csv`: one row per scan

The trace records what the scanner decided for each scan before any person corrected it. It is a separate file. The scanner exports it only when the person chooses to, and a reader must never treat it as a collection.

| Column | Required | Meaning |
|---|---|---|
| `scan_id` | yes | A version 7 UUID made on the phone for this scan, in lowercase. |
| `scanned_at` | yes | An RFC 3339 time with the phone's offset from UTC. |
| `decision` | yes | `accepted`, `asked`, or `refused`: what the scanner did without help. A card typed by hand, with no scan behind it, is recorded as `asked`. |
| `offered` | no | The printing the scanner accepted, or the one it listed first when it asked, written as `card_id/set_code/edition/collector_number/art_variation/finish`. A missing part is left empty between its slashes. |
| `score` | no | The score behind the decision, as the recognition method reports it, to two decimal places. |
| `method` | yes | The name and version of the recognition method, or `manual` when the build had none loaded. |
| `final` | no | The printing saved in the end, in the same form as `offered`. Empty when nothing was saved. |
| `corrected` | yes | `yes` when a copy was saved and its printing or finish differs from what the scanner offered, or the scanner offered nothing. Otherwise `no`. |
| `lot_id` | no | The lot the scan was saved into, when it was saved. |

## Fixtures

[`fixtures/collection-v0.csv`](fixtures/collection-v0.csv) and [`fixtures/scan-trace-v0.csv`](fixtures/scan-trace-v0.csv) hold three lots and three scans: two Flesh and Blood lots the scans saved, one accepted and one asked about and then corrected, a refused scan, and a Magic lot with its frame, border, and promo, imported with no scan behind it. They fix the shape of the files and nothing else. The card identifiers in them are placeholders, not real printings.

The core writes both files for the iPhone and Android scanners alike. The vectors in [`vectors.jsonl`](vectors.jsonl) hold the lots and scans the fixtures are written from: `cargo test -p riffle-core-scan` compares what the core writes with the fixtures byte for byte, and every binding runs the same vectors and must give the same bytes as Rust.
