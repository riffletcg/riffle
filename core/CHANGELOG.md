# Changelog

All notable changes to the core, newest first. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow [Semantic Versioning](https://semver.org/) (0.x: anything may change at a minor bump). The core is versioned apart from the rest of the repository, and every result names the version that judged it.

Work in progress goes under **Unreleased** and moves into a version heading at release time.

## [Unreleased]

### Added
- `riffle-core-pairings`: an event's standings, and its next round paired by the Swiss system (`standings`, `pair_round`), with vectors in `core/contracts/pairings/`.
- `riffle-core-lists`'s measures: the swaps between every two of a set of lists (`list_swaps`), a main deck's shape (`list_shape`), and the distance between two shapes (`shape_distance`), correctly rounded as Python's `math.dist` is, with vectors in `core/contracts/measures/`.
- `sync_apply_all`: operations applied together in one transaction, all or none, giving the row ids in order or the place and problem of the first that failed; every binding runs its vectors in `core/contracts/sync/apply-all.jsonl`.
- `search_dataset` names the items a list can be built from in `collectible`; a list's lines are matched only to their names and printings.
- One Cargo workspace at the repository's root, on a pinned stable toolchain, with the core's crates as its members.
- `riffle-core-api`: the plain data that crosses into every host language (records, enumerations, strings, numbers, lists, and maps), the result shape, and every code a result can carry. Every result has a stamp that names the core's version and, where it read one, the release.
- `riffle-core-names`: the three forms of a name. `fold` is the form names are compared in, `seed` the form a printed name takes inside an identifier's seed, and `handle` the form of a player's handle.
- `riffle-core-query`: the search language. A parser that knows each game's fields, and an evaluator over rows of plain data.
- `riffle-core-lists`: list text read into entries for card games and army games; entries matched to items by an identifier, by set and number, or by name; the format definition as data; and a resolved list checked against a format in one market. A format this core is too old to read gives `not_checked` with `update_required`, never `legal`.
- `riffle-core-math`: exact hypergeometric and multivariate hypergeometric draws, mulligan rules, and whether a cost can be paid from the sources seen. Each probability is a fraction in lowest terms with its nearest double.
- `riffle-core`: the functions every host language calls, written once and marked for PyO3 (the Python package `riffle_core`), for UniFFI (Swift and Kotlin), and for `wasm-bindgen` (the browser). `core/bindings/README.md` says how each binding is built and what was measured.
- Contracts in `core/contracts/`: the grammar of list text, the search language and its fields by game, the schema of a format definition with examples, the schema of every result, every code, and vectors that the Rust tests and each binding's tests run. English messages for every code are in `core/messages/en.json`, in ICU MessageFormat.
- Fuzz targets for the list text parser and the search parser in `core/fuzz/`.
- `riffle-core-recognition`: the recognition index and the rule a scan is decided by. An index is one file, searched where it lies, that holds a fingerprint for each printing with what is printed on it, and the threshold, margin, and weights a scan is held against. A scan takes a fingerprint and the text read from the card and gives accept, ask, or refuse with the numbers it decided by. The crate makes no fingerprints and is not tied to a way of making them. `core/contracts/recognition/` holds the format, a fixture, and vectors; the crate's README holds measured sizes and times.
- `riffle-core-crypto`: a person's master key; its wrapping by a passkey's PRF output, by a passphrase, and by the recovery words; approval of a new device; a space's keys and their rotation; and the encryption of a row for its space, id, and version. `core/contracts/crypto/` holds the algorithms and forms, and vectors every binding opens.
- `riffle-core-store`: the local database a signed-in device keeps, in SQLite.
- `riffle-core-sync`: the device half of sync. Changes are applied locally first, queued, sent as named operations, and merged on the device. `core/contracts/sync/` holds the contract with the service. Behind the `cases` feature the crate holds a stand-in for the service and the nine cases both halves must pass.
- `riffle-core-imports`: a reader for Magic: The Gathering Arena's log, which gives the person's own matches, games, decks, draft picks, ranks, and inventory, and nothing that names an account or a player. `core/contracts/imports/arena/` holds what is read and a made-up sample.
- All of the above through the bindings, with the vectors, the sample log, and a round of sync run by the Python, browser, and Swift tests. Each binding's tests also open what the others sealed.
- A fuzz target for the Arena log reader.
- Codes for recognition, the cryptography, the local database, sync, and imports, with their English messages, and their results in `core/contracts/results/schema.json`.
- `riffle-core-math`'s `wilson`: a share with its 95 percent Wilson score interval.
- `riffle-core-recognition`'s `read_printed`, the stack counter, `calibrate`, `read_photo`, and `fingerprint_picture`, with the code `recognition.method_unknown`.
- `riffle-core-query`'s `search_dataset`, which joins a release's three search tables into the rows a search reads.
- The browser's local database, kept in the origin's private file system (`sync_keep_in_browser`, in a dedicated worker).
- The Kotlin binding, tested on the JVM.
- A boolean `Value`, in every binding, so a table's row can carry a column such as `collectible` as it is published. `search_dataset` carries a boolean column into the rows and keeps `collectible` apart, as it keeps the other columns that say what a row is.

### Changed
- `RIFFLE_BLESS` rewrites only the expectations that changed, keeping every other line and every line's own order of keys, and writes no file that has nothing to change.
- `update_required` now also names a sealed form, a recognition index, a sync protocol, or a local database that is newer than this core reads. Its English message begins "Riffle needs an update before it can go on".
- The browser's module and the other bindings now carry SQLite, which makes each about three times its earlier size. `core/bindings/README.md` has the numbers.
- 64-bit counts cross into the browser as JavaScript numbers.
- Kotlin's `Value.Map` is `Value.TextMap`.

### Fixed
- Signing out left a person's rows readable: in the browser the database stayed in the origin's private file system, and on every platform SQLite kept deleted rows in its free pages. The local database now overwrites what it deletes, and signing out removes the database through the storage SQLite opened it in, which in the browser empties the pool's file.
- Python's `True` and `False` crossed into the core as the integers 1 and 0.
