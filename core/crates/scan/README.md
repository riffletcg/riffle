# riffle-core-scan

The scanner's saved cards, written once for the iPhone and Android apps: the lots and scans in the local database, the two files a tester exports, the printings file beside a recognition index, the finishes and editions each game prints, and a scan session's settings.

## Who owns what

| | Owns | Does not own |
| --- | --- | --- |
| `riffle-core-scan` | What a scan, a placement, and a removal do to the lots and the ledger; the repair of a move a crash cut short; `collection.csv` and `scan-trace.csv`; reading a collection file, `collection.csv` or another app's export, and matching its rows to printings; reading and writing a printings file; the finish, edition, and condition lists by game; the session's settings. | The clock, the camera, the recognition index, the words a person reads. |
| `riffle-core-sync` and `riffle-core-store` | The database, the queue of changes for the service, and how each operation is applied. | What a lot or a scan is. |
| The app | The database's path, the space it caches, the moment of each change and its offset from UTC, and every sentence on the screen. | Any rule of the ledger or the files. |

## The ledger

A copy reaches a lot in two ways only: the scanner accepts it, or a person places it. A lot is a `holdings` row with its printing, finish, and condition; its quantity is the sum of the `ledger_transactions` that name it. Each `scans` row names the lot its copy is in, so the two exported files always agree.

A move is one call of `sync_apply_all`: the ledger transaction, the scan's lot, and the lots it touches are written together or not at all. A lot outlives its copies: the lot a copy left is kept when it is emptied, because it is the only record of the holding its gains name, and a copy that goes back to the holding goes back to that lot. `open` repairs a database a crash left half-written: it finishes a move whose ledger transaction was written but whose scan still names the old lot, and saves an accepted scan the ledger never named. Every change is queued for the service; nothing here sends it.

Ids are version 7 UUIDs made from the moment the app gives, so ids made later sort later. Times are kept to the millisecond with the offset of the place they happened in, as `2026-12-01T19:02:11.250-05:00`, and written to the second in the exported files.

## The files

`collection.csv` has one row per lot, and `scan-trace.csv` one row per scan. Their columns, quoting, and line endings are specified in `core/contracts/scan/collection-csv-v0.md`, and the fixtures beside it are held byte for byte by `tests/exports.rs` and by every binding's contract test.

`read_collection` reads `collection.csv` back, and the collection exports of ManaBox, Moxfield, Archidekt, Dragon Shield, and TCGplayer (the app's and a seller's), into the same rows: a holding, its quantity, what one copy cost where the file states it, and the identifier the app gave the printing, if any. Each app's columns are one layout in `src/collections.rs`, whose comment names the source that confirmed it. Delver Lens has no layout of its own: it exports through presets that copy the other apps' layouts, so a person exports with its Moxfield or TCGplayer preset. A purchase price is read as the cost of one copy, and only where its currency is known: ManaBox's own column, US dollars for Dragon Shield, or the currency the person names for Moxfield and Archidekt, whose files name none. TCGplayer's prices are market prices and are never read as a cost. A row of no copies is left out and counted in `skipped_empty`, and a row of sealed product is left out with a warning. `import_collection` records the copies whose cost the file states as bought for that cost, in a ledger transaction of their own, apart from those with none, and keeps a matched row's copies as the card and printing it was matched or settled to, with the card's pitch and that product's set, number, card id, edition, and art, and the frame, border, and promo the release gives it. `settle_import_row` settles a row that fit several cards, adding its copies, and a row whose set and number fit several printings of its card, which may be settled again to correct it, moving its copies to the printing chosen by an `adjust` that names the import. `preview_import` gives the counts an import would, its layout, and its warnings, and writes nothing. `count_copies` adds copies to a lot or takes them out of the collection, for money or none, balanced against `cash`; `move_copies` takes copies to the lot of another holding, opening one where none is kept, or out of the collection; and `collection_gains` gives each sale's gain with the holding it sold. A count and a move are each one ledger transaction, applied with the lots they touch, and their ids come from the moment and what they do, so the same call at the same moment makes the same row. `match_collection` matches a game's rows to a release's printings as `riffle-core-lists` matches a list's lines: by that identifier, then by set code and collector number, then by name.

## Settings

A session's mode, set and language limits, finish, condition, and whether the first-run screen was read are kept in the store's meta table under `scan_settings`. They belong to the device and are never synced. A database with none gives the usual settings: ask on a thin lead, no limits, three candidates, the normal finish, and no condition. Settings that cannot be read give the usual ones with `scan.settings_unreadable`.
