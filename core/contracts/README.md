# The core's contracts

What the core promises, written as data that every language can read: the grammar of list text, the search language, the format definition, the recognition index, the forms of keys and ciphertexts, the changes a device and the service exchange, the shape of every result, and vectors that say what each of them gives for a given input.

The Rust tests run every vector. The tests of the Python, browser, Swift, and Kotlin bindings run the list text, recognition, printed text, and cryptography vectors, the sample log, the sync round, and the operations applied all or none through the generated binding, so a binding that changed a result would fail its own tests.

| Folder | What it holds |
| --- | --- |
| `list-text/` | `grammar.md`, the vectors for reading text (`vectors.jsonl`), and the vectors for matching what was read against a release (`resolve.jsonl`). |
| `query/` | `grammar.md`, the fields each game's searches can name (`fields.json`), `vectors.jsonl`, and the vectors for joining a search dataset's three tables (`dataset.jsonl`). |
| `format/` | The schema of a format definition (`format.schema.json`), example formats (`examples/`), and the vectors for checking a list against a format (`vectors.jsonl`). |
| `results/` | The schema of every result (`schema.json`) and every code a result can carry (`codes.json`). The words for each code are in `core/messages/`. |
| `names/` | The vectors for the three forms of a name. |
| `math/` | The vectors for the draw, mulligan, and cost calculations, as exact fractions, and for a share's Wilson score interval, to the last bit. |
| `recognition/` | The format of a recognition index and the rule a scan is decided by (`index.md`), a made-up index as its entries (`index.json`) and as its file (`fixture.index`), `vectors.jsonl`, and the vectors for reading a card's printed text (`printed-text.jsonl`), for reading a photograph (`photos.jsonl`), and for measuring a threshold and a margin (`calibration.jsonl`). |
| `crypto/` | The algorithms, the sealed form, and what each key wraps (`README.md`), and sealed forms with what each opens to (`vectors.jsonl`). |
| `sync/` | What a device sends and the service answers (`README.md`), one round every binding runs against a local database (`round.json`), and operations applied together, all or none (`apply-all.jsonl`). |
| `imports/` | For each game client's log the core reads, what is read from it, a made-up sample, and what the reader gives for the sample. |
| `measures/` | The vectors for the swaps between lists, a list's shape, and the distance between shapes. |
| `pairings/` | The vectors for an event's standings and the pairing of its next round. |
| `fixtures/` | A small made-up release for each game that the vectors search, resolve against, and check against. The names are real ones; the other values are written for the tests and are not a record of any game. |

## Vectors

A vector file holds one JSON object to a line. Every vector has a `name`, which says what it shows, its inputs, and `expected`, the result as JSON without its `stamp`. The stamp is left out so that a vector does not change with the core's version; the tests check it on its own.

| File | Inputs | Result |
| --- | --- | --- |
| `list-text/vectors.jsonl` | `game`, `input` | `list_text` |
| `list-text/resolve.jsonl` | `game`, `input`, and optionally `external_ids`, one for each entry in order | `resolved_list`, against the game's fixture |
| `format/vectors.jsonl` | `game`, `input`, `market`, and `format`: the name of an example, or a whole document | `check`, against the game's fixture |
| `query/vectors.jsonl` | `game`, `query` | `matches`, over the rows of the game's fixture |
| `query/dataset.jsonl` | `game`, and the rows of `items`, `printings`, and `names`, each as `columns` | `search_dataset` |
| `names/vectors.jsonl` | `form` (`fold`, `seed`, or `handle`), `input` | a string |
| `math/vectors.jsonl` | `function` and its arguments by name | `odds`, `distribution`, `chance`, `mulligans`, `castability`, or `proportion` |
| `recognition/vectors.jsonl` | `fingerprint`, `signals`, `settings` | `scan`, against `recognition/fixture.index` |
| `recognition/printed-text.jsonl` | `game`, `lines` | the signals the lines show, which have no stamp |
| `recognition/photos.jsonl` | `function`, `picture` as text, and `method`, or `index` and `lines` | `photo_reading`; `index` names `fixture` for the fixture index |
| `recognition/calibration.jsonl` | `probes` | `calibration` |
| `crypto/vectors.jsonl` | `function` and its `arguments` by name | `opened` |
| `measures/vectors.jsonl` | `function`, and `zones`, `cards`, or the shapes `a` and `b` | `swaps`, `shape`, or a number |
| `pairings/vectors.jsonl` | `function` (`pair_round` or `standings`), `players`, and the `tables` played | `round` or `standings` |
| `sync/apply-all.jsonl` | `space_id`, `operations`, and the `entity` whose rows are read after | `applied_all`, as `applied`, and the ids of the rows `held` |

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
