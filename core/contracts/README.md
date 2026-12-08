# The core's contracts

What the core promises, written as data that every language can read: the grammar of list text, the search language, the format definition, the recognition index, the forms of keys and ciphertexts, the changes a device and the service exchange, the shape of every result, and vectors that say what each of them gives for a given input.

The Rust tests run every vector file, and so do the tests of the Python, browser, Swift, and Kotlin bindings, through the generated binding, so a binding that changed a result fails its own tests. Each run also writes its results as the core wrote them to `target/contracts/<language>/`, one file for each file of the contracts under the same path, and each language's files must be the same bytes as Rust's (see `core/bindings/README.md`).

| Folder | What it holds |
| --- | --- |
| `list-text/` | `grammar.md`, the vectors for reading text (`vectors.jsonl`), and the vectors for matching what was read against a release (`resolve.jsonl`). |
| `query/` | `grammar.md`, the fields each game's searches can name (`fields.json`), `vectors.jsonl`, the vectors for checking a search without running it (`check.jsonl`), for joining a search dataset's three tables (`dataset.jsonl`), for the order a search's items are shown in (`order.jsonl`), and for searching entries of prose, such as rules sections and questions (`text.jsonl`). |
| `format/` | The schema of a format definition (`format.schema.json`), example formats (`examples/`), and the vectors for checking a list against a format (`vectors.jsonl`). |
| `results/` | The schema of every result (`schema.json`) and every code a result can carry (`codes.json`). The words for each code are in `core/messages/`. |
| `messages/` | The vectors for the words of a code, as every binding's `message` gives them (`vectors.jsonl`). |
| `names/` | The vectors for the three forms of a name. |
| `math/` | The vectors for the draw, mulligan, and cost calculations, as exact fractions, for reading a mana cost, for the cards seen by a turn, and for a share's Wilson score interval and an archetype's expected win rate against a field, to the last bit. |
| `recognition/` | The format of a recognition index and the rule a scan is decided by (`index.md`), a made-up index as its entries (`index.json`) and as its file (`fixture.index`), a picture of a drawn card as its pixels (`card.rgba`), `vectors.jsonl`, and the vectors for reading a card's printed text (`printed-text.jsonl`), for reading a photograph (`photos.jsonl`), for measuring a threshold and a margin (`calibration.jsonl`), and for counting a stack of cards frame by frame (`stack.jsonl`). |
| `crypto/` | The algorithms, the sealed form, and what each key wraps (`README.md`), and sealed forms with what each opens to (`vectors.jsonl`). |
| `sync/` | What a device sends and the service answers (`README.md`), one round every binding runs against a local database (`round.json`, described in the README), and operations applied together, all or none (`apply-all.jsonl`). |
| `imports/` | For each game client's log the core reads, what is read from it, a made-up sample, and what the reader gives for the sample. |
| `measures/` | The vectors for the swaps between lists, a list's shape, and the distance between shapes. |
| `pairings/` | The vectors for an event's standings, the pairing of its next round, and each player's chance of making its cut. |
| `scan/` | The two files a scanner exports (`collection-csv-v0.md`) and a fixture of each, and the vectors for writing them, for the finishes, editions, and conditions each game offers, for reading and writing a printings file and building a search index from one, and for reading a collection file, `collection.csv` or another app's export, and matching its rows to printings (`vectors.jsonl`); and the vectors for previewing a collection file, importing it into a local database, running it again, and undoing it, and for counting and moving the copies of a lot and the gains they make (`imports.jsonl`). |
| `fixtures/` | A small made-up release for each game that the vectors search, resolve against, and check against. The names are real ones; the other values are written for the tests and are not a record of any game. |

## Vectors

A vector file holds one JSON object to a line. Every vector has a `name`, which says what it shows, its inputs, and `expected`, the result as JSON without its `stamp`. The stamp is left out so that a vector does not change with the core's version; the tests check it on its own. A vector that gives several results expects them as an array, in the order they are given.

| File | Inputs | Result |
| --- | --- | --- |
| `list-text/vectors.jsonl` | `game`, `input` | `list_text` |
| `list-text/resolve.jsonl` | `game`, `input`, and optionally `external_ids`, one for each entry in order, and the rows of `items`, `printings`, and `names`, each as `columns` | `resolved_list`, against the game's fixture, or against the tables given, from `resolve_list` and from the `resolve_list` of a `SearchIndex` of the same release, which must agree; an index built `from_tables` matches only the collectible items, so the function is given their names and products |
| `format/vectors.jsonl` | `game`, `input`, `market`, and `format`: the name of an example, or a whole document | `check`, against the game's fixture |
| `query/vectors.jsonl` | `game`, `query` | `matches`, over the rows of the game's fixture, from `search` and from one `SearchIndex` of the fixture, which must agree |
| `query/check.jsonl` | `game`, `query` | `query_check` |
| `query/dataset.jsonl` | `game`, and the rows of `items`, `printings`, and `names`, each as `columns` | `search_dataset`, from `search_dataset` and from the `dataset` of a `SearchIndex` built `from_tables`, which must agree |
| `query/order.jsonl` | `items`, each an `id` and a `name`, and optionally `asked`, the folded name a search asks for | `ordered`, from `order_items` and from a `SearchIndex` whose rows are the items, which must agree |
| `query/text.jsonl` | `search`, and `entries`, each a list of `parts` | `text_found` |
| `names/vectors.jsonl` | `form` (`fold`, `seed`, or `handle`), `input` | `normalized` |
| `messages/vectors.jsonl` | `problem`, `language` | the words, as a JSON string |
| `math/vectors.jsonl` | `function` and its arguments by name; `ledger_gains` gives `transactions`, each a row of `ledger_transactions` as `sync_rows` gives it; `resampled_matchups` gives an `archetype`, its `matchups`, and several `fields` | `odds`, `distribution`, `chance`, `mulligans`, `castability`, `mana_cost`, `cards_seen`, `proportion`, `expected_win_rate`, `bootstrap`, or `gains`; `expected_win_rate` from the function and from a `ResampledMatchups` of the matches, which must agree, and for `resampled_matchups` an array of `expected_win_rate`, one for each field, from one `ResampledMatchups` |
| `recognition/vectors.jsonl` | `fingerprint`, `signals`, `settings` | `scan`, against `recognition/fixture.index` |
| `recognition/printed-text.jsonl` | `game`, `lines` | `printed` |
| `recognition/photos.jsonl` | `function`; `picture` as text, or `card`: its `width`, `height`, `corners`, and `pixels`, the name of a file in `recognition/`; and `method`, or `index` and `lines` | `photo_reading`; `index` names `fixture` for the fixture index |
| `recognition/calibration.jsonl` | `probes` | `calibration` |
| `recognition/stack.jsonl` | `steady_frames`, and `frames`, each with `card` (whether a card is in view) or `tap`, and the `offered` printing | an array of `stack_count`: the count as it starts, then after each frame |
| `scan/vectors.jsonl` | `function` and its arguments by name; `match_collection` gives `game`, the collection's `text`, and optionally the rows of `items`, `printings`, and `names`, each as `columns`; `index_from_printings` gives `game` and `printings`; `is_same_printing` and `is_same_holding` give the two printings or holdings `a` and `b` | `file_text`, `printing_choices`, `printings`, `collection`, `resolved_list`, or `search_dataset`, the dataset of a `SearchIndex` built `from_printings`, or for `is_same_printing` and `is_same_holding` `true` or `false`; a collection is matched against the game's fixture, or against the tables given, by `match_collection` and by the `match_collection` of a `SearchIndex` of the same release, which must agree, as for `list-text/resolve.jsonl` |
| `scan/imports.jsonl` | `space_id`, `game`, `file_name`, the file's `text`, optionally the rows of `items`, `printings`, and `names`, each as `columns`, to match against in place of the fixture, and `steps`, each a `function` (`preview_import`, `import_collection`, `rerun_import`, `settle_import_row`, `undo_import`, `count_copies`, `move_copies`, or `collection_gains`), the moment `at`, `release` when the step matches against the game's fixture rather than nothing, the `left_out` items of a rerun, the `row`, `item_id`, and `product_id` a settling chooses, the `lot_id` a count or a move takes, the `quantity`, `paid`, and `day` of a count, and the `copies` and `holding` of a move; each step after the first acts on the import the first made | an array of `imported`, `booked`, or `gains`, one for each step, then `rows` of `imports`, `import_rows`, `ledger_transactions`, and `holdings`, from a local database of its own; each step is also taken through a `SearchIndex` of the same release (of no rows when the step names none) on a second database, and the results and rows must agree |
| `crypto/vectors.jsonl` | `function` and its `arguments` by name | `opened`, or `passphrase_wrap` for `wrap_by_passphrase`, whose wrap is new each time, so only a refusal is a vector |
| `measures/vectors.jsonl` | `function`, and `zones`, `cards`, or the shapes `a` and `b` | `swaps`, `shape`, or `distance` |
| `pairings/vectors.jsonl` | `function` (`pair_round`, `standings`, or `cut_odds`), `players`, the `tables` played and in progress, and for `cut_odds` the `projection` | `round`, `standings`, or `cut_odds` |
| `sync/apply-all.jsonl` | `space_id`, `operations` applied together, optionally `then`, operations each applied alone after them, and the `entity` whose rows are read after | an array of `applied_all`, an `applied` for each of `then`, `rows`, and the `progress` of `sync_status` after |

The result names are the definitions in `results/schema.json`, and the Rust tests check every result against its definition.

## Changing a vector

Add or edit a line by hand, with `"expected": null` for a new one. Then fill the expectations in from the code and read every changed line before keeping it:

```
RIFFLE_BLESS=1 cargo test -p riffle-core --test contracts
git diff core/contracts
```

Only a vector whose expectation differs from what the code gives is rewritten, and only its `expected`: every other line, and every other member of a rewritten line, keeps the bytes and the order of keys it was written with, and a file with nothing to change is not written. A vector whose expectation changed without its input changing is a change to the contract. It needs a line in `core/CHANGELOG.md`, and, where a result's shape changed, a new version of the core.

`query/fields.json` is filled in the same way by `RIFFLE_BLESS=1 cargo test -p riffle-core-query --test fields_contract`.

The same command fills in `recognition/fixture.index` from `recognition/index.json`, `imports/arena/sample.json` from `sample.log`, and `expected` in `sync/round.json`. The cryptography vectors are not filled in this way, because a sealed form is different every time it is made: `crypto/README.md` says how they were written and why the file that is kept must stay.
