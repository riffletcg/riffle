# The core's bindings

The core is Rust. Python, the browser, Swift, and Kotlin each call it through a generated binding, so a rule is written once and gives the same answer everywhere.

This folder holds one crate, `riffle-core` (`src/`), and one package for each host language. The crate is a list of functions, and two objects, the search index and resampled matchups. Each function is one call into a rule crate with owned plain data in and out, and each is written once: the `python`, `uniffi`, and `wasm` features mark the same list for PyO3, for UniFFI (Swift and Kotlin), and for `wasm-bindgen`. The data's types are in `core/crates/api`, marked for the same three generators. No function here, and no generated package, holds logic.

The list in `src/lib.rs` also names every record, enumeration, and result type, and the generators' lists are made from it, so nothing is listed twice. A unit test fails when a type of `core/crates/api` is missing from it, or when a function gives a result that has no writer (see below).

| Folder | Package | Generator | Tested here |
| --- | --- | --- | --- |
| `python/` | the wheel `riffle-core`, imported as `riffle_core` | PyO3, built by maturin | yes |
| `wasm/` | the package `riffle-core` | `wasm-bindgen`, with TypeScript types from tsify | yes, under Node |
| `swift/` | the Swift package `RiffleCore` | UniFFI | yes, on macOS; built for iOS, not run there |
| `kotlin/` | a Gradle library | UniFFI | yes, on the JVM; built for Android by `android/scripts/build-core`, not run there |

## What may cross

Only plain data crosses: records, enumerations of names, strings, numbers, booleans, lists, and maps with string keys. Nothing with a lifetime, a generic parameter, a trait object, a pointer, a callback, or a handle to something that lives in Rust, with two exceptions, the search index and resampled matchups below.

Three rules follow from that.

- **No errors cross.** What can go wrong is in the result's `problems` or `errors`, as codes with parameters, and the words for a code are in `core/messages/`. Every function gives a result record with its stamp, except the writers below, which give text, and five that give a plain value: `version` (text), `sync_protocol` (a number), `unload_index` (whether an index of that name was loaded), and `is_same_printing` and `is_same_holding` (whether two printings, or two holdings, are one).
- **Exact numbers cross as text.** A probability is a fraction whose numerator and denominator are decimal strings, with the nearest double beside them, because no two of these languages share a big integer.
- **The order of a map's keys is not part of a result.** Where bytes matter, the core writes the JSON itself, with keys sorted: each result type has a writer named for it (`list_text_to_json`, `scan_to_json`, and so on, `listTextToJson` in Swift and Kotlin) that gives the JSON its definition in `core/contracts/results/schema.json` describes.

### The first exception: the search index

`search` takes a game's rows and answers one search. A device that searches a whole release, about 100,000 printings for Magic, would send every row across the binding for every search, and fold every row's text again: 8 seconds a search in the browser. So a host builds a `SearchIndex` once from a release's three search tables, and asks it as many searches as it likes. The tables cross in once, when it is built, and the joined dataset crosses out once, if the host asks for it; each search sends only its text in and the ids it matched out.

| Language | Build it | Ask it | Let it go |
| --- | --- | --- | --- |
| Python | `SearchIndex.from_tables(game, release, items, printings, names)`, or `SearchIndex.from_printings(game, release, printings)` | `index.search(text)`, `index.order_items(asked, ids)`, `index.resolve_list(list)`, `index.match_collection(collection)`, `index.preview_import(database, text, currency)`, `index.import_collection(database, text, file_name, currency, at)`, `index.rerun_import(database, import_id, left_out, at)`, `index.settle_import_row(database, import_id, row, item_id, product_id, at)`, `index.dataset()` | when the last reference goes |
| Browser | `SearchIndex.from_tables(game, release, items, printings, names)`, or `SearchIndex.from_printings(game, release, printings)` | `index.search(text)`, `index.order_items(asked, ids)`, `index.resolve_list(list)`, `index.match_collection(collection)`, `index.preview_import(database, text, currency)`, `index.import_collection(database, text, file_name, currency, at)`, `index.rerun_import(database, import_id, left_out, at)`, `index.settle_import_row(database, import_id, row, item_id, product_id, at)`, `index.dataset()` | `index.free()`, which a page must call: the index is in the module's memory, which JavaScript's collector does not see |
| Swift | `SearchIndex.fromTables(game:release:items:printings:names:)`, or `SearchIndex.fromPrintings(game:release:printings:)` | `index.search(text:)`, `index.orderItems(asked:ids:)`, `index.resolveList(list:)`, `index.matchCollection(collection:)`, `index.previewImport(database:text:currency:)`, `index.importCollection(database:text:fileName:currency:at:)`, `index.rerunImport(database:importId:leftOut:at:)`, `index.settleImportRow(database:importId:row:itemId:productId:at:)`, `index.dataset()` | when the last reference goes |
| Kotlin | `SearchIndex.fromTables(game, release, items, printings, names)`, or `SearchIndex.fromPrintings(game, release, printings)` | `index.search(text)`, `index.orderItems(asked, ids)`, `index.resolveList(list)`, `index.matchCollection(collection)`, `index.previewImport(database, text, currency)`, `index.importCollection(database, text, fileName, currency, at)`, `index.rerunImport(database, importId, leftOut, at)`, `index.settleImportRow(database, importId, row, itemId, productId, at)`, `index.dataset()` | `close()`, or `use { }`; otherwise when the collector finds it |

`from_tables` takes the rows of the release's `items`, `printings`, and `names` tables, joins them as `search_dataset` does, and keeps the joined dataset. `from_printings` takes a printings file's printings, as `read_printings` gives them, writes those three tables from them (an item for each `item_id`, named by its English printing, with its other names and, in Flesh and Blood, its pitch colour as a qualifier), and builds from the tables, so an app that ships a printings file builds no tables of its own; `dataset()` gives it back, byte for byte what `search_dataset` gives for the same tables, for a host that also matches lists against the release. A host that already holds joined rows builds the index from them with the constructor, `SearchIndex(game, release, rows, names, products)` (`new SearchIndex(...)` in the browser), whose rows, names, and products are those `search_dataset` gives for the game. `search` gives what the function `search` gives over the same rows, byte for byte, and `order_items` gives the items of the ids it is given, each once, in the order a search's answer shows them, by each item's own name: what the function `order_items` gives for those items and names. The function `search` builds an index of the rows it is given and asks it once, so there is one path through the core.

The index also matches lists against the release, so that a list crosses in alone rather than with every name and product: `resolve_list` gives what the function `resolve_list` gives for the same list, names, products, and the index's release, byte for byte. An index built `from_tables` matches a line only to the items the dataset names collectible, as a host gives the function only their names and products; one built with the constructor matches every name and product it was given. Building the index makes its names and products ready to match against once, and the function makes the same rows ready and asks once, so here too there is one path. A collection file is matched the same way: `match_collection`, `preview_import`, `import_collection`, and `rerun_import` give and do what the functions of those names give and do for the same collection, file, or import, the index's game, its names and products, and its release; they take no game, names, products, or release of their own. The index's `rerun_import` leaves out the items it is given, as the function does when it is given the names and products of the others only, and its `settle_import_row` takes the id of the product chosen, which it finds among its own, where the function takes the product. Building the index folds every row's text, and is the slow part: build it once for each game and release, off the page's thread, and keep it until the release changes. An index never changes after it is built, holds no storage, and may be asked from any thread; an import through it writes only to the database at the path it is given, as the function does.

### The second exception: resampled matchups

`expected_win_rate` resamples an archetype's decided matches 2,000 times to give its interval, and then weighs them by the field. The resampling depends on the matches alone, and is nearly all the work: for 100,000 matches over 30 archetypes, every archetype's rate against a field takes about 290 ms in the browser, and a page whose reader moves the field's weights asks for all of them again at each move. So a host resamples each archetype's matches once into `ResampledMatchups`, and weighs them against as many fields as it likes: about 3 ms for all 30 archetypes. Each answer is what `expected_win_rate` gives for the same matches and field, byte for byte; the function builds one and asks it once, so there is one path through the core.

| Language | Build it | Ask it | Let it go |
| --- | --- | --- | --- |
| Python | `ResampledMatchups(archetype, matchups)` | `resampled.expected_win_rate(field)` | when the last reference goes |
| Browser | `new ResampledMatchups(archetype, matchups)` | `resampled.expected_win_rate(field)` | `resampled.free()`, which a page must call |
| Swift | `ResampledMatchups(archetype:matchups:)` | `resampled.expectedWinRate(field:)` | when the last reference goes |
| Kotlin | `ResampledMatchups(archetype, matchups)` | `resampled.expectedWinRate(field)` | `close()`, or `use { }`; otherwise when the collector finds it |

It is an object rather than a record the host keeps, because the resampled table is large: one count for each opponent met and each replicate, 58,000 for an archetype that met 29 others, and 1.74 million for a page of 30 archetypes. As a record, all of it would cross into the core at every move of a weight, and in the browser to the worker first; copying the 30 tables to a worker alone takes about 16 ms, five times the weighing. As an object only the field crosses in and the result out. Matches that `expected_win_rate` refuses as too many (more than 100,000) are not resampled, and every field weighed against them is answered with the same problem. Like the search index, it never changes after it is built, holds no storage, and may be asked from any thread.

## A problem's words

Every result's problems are codes with parameters. `message(problem, language)` gives a problem's words, from `core/messages/`, in the language asked for, or in English when the core has no words in it; every binding and app shows a problem through it, so the words are written once.

## When something goes wrong in the core

A panic is a bug in the core, never an answer: every failure the core expects is a code in a result. What a panic does depends on the language:

| Language | What a panic does |
| --- | --- |
| Rust | It unwinds to the caller, as any panic does. |
| Python | It raises `pyo3_runtime.PanicException`, which derives from `BaseException`, so `except Exception` does not catch it. |
| Browser | The module stops with a `WebAssembly.RuntimeError` (`unreachable`), after writing the panic's message to the console as an error. The module's memory may be left half changed, so the page loads the module again before calling it. |
| Swift | The program stops: the generated Swift calls the core with `try!`. |
| Kotlin | It throws `InternalException` with the message `Rust panic`. |

## Calls that take a while

Most calls take microseconds. Five kinds do not, and each blocks the thread that makes it: every `sync_*` function, and `preview_import`, `import_collection`, `rerun_import`, `settle_import_row`, `undo_import`, `count_copies`, `move_copies`, and `collection_gains`, which open the local database and read or write it; `open_index`, which reads a recognition index from its file; `wrap_by_passphrase` and `unlock_by_passphrase`, which stretch the passphrase with Argon2 and take a large part of a second by design; building a `SearchIndex` of a whole release (about 1.2 seconds in the browser for 100,000 printings, from its tables), and `search_dataset`; building `ResampledMatchups`, and `expected_win_rate`, which builds one (about 1.6 ms for every 1,000 matches in the browser, so up to about 160 ms at the 100,000 allowed); and `ledger_gains`, which replays every transaction of a ledger it is given. In Swift and Kotlin, make these calls off the main thread (a `Task.detached` or an actor in Swift, `Dispatchers.IO` in Kotlin), and in the browser from a worker.

`open_index` is the binding for systems with files, so the browser's binding lacks it: a page fetches the index and gives its bytes to `load_index`.

## Building and testing

All commands run from the repository's root. The generated sources for Swift, Kotlin, and the browser are not kept in git; `core/bindings/generate` makes them, and prints each step.

**Rust.** The same functions with no feature, and every contract vector:

```
cargo test -p riffle-core
```

**Python.** The package builds itself through its `pyproject.toml`, with type stubs read out of the compiled library. The repository's own project depends on it and passes the build argument for the stubs, so `uv sync` builds and installs it. To build it again after the Rust changed, and to test it:

```
uv pip install --python .venv/bin/python --reinstall-package riffle-core ./core/bindings/python
.venv/bin/python -m pytest core/bindings/python/tests
```

Outside this repository the build argument is given by hand: `--config-setting build-args=--generate-stubs`.

To make it a dependency of another project in this repository, that project's `pyproject.toml` names it as a path source and passes the same build argument:

```toml
[project]
dependencies = ["riffle-core"]

[tool.uv]
config-settings-package = { riffle-core = { build-args = "--generate-stubs" } }

[tool.uv.sources]
riffle-core = { path = "core/bindings/python" }
```

The wheel is built against Python's stable interface, so one wheel for a platform serves every Python from 3.12 on.

**The browser.** Needs the `wasm-bindgen` command at the version in `Cargo.lock` (`cargo install wasm-bindgen-cli --version 0.2.130 --locked`), and the toolchain's `llvm-tools` component (`rustup component add llvm-tools`), whose archiver joins SQLite's objects:

```
core/bindings/generate wasm
cd core/bindings/wasm && node --test tests/
```

The output in `wasm/pkg/` is an ES module with an `init` function that takes the `.wasm` file's address, and TypeScript definitions for every record and function.

**Swift.** Needs Xcode, whose `xcodebuild` joins the libraries:

```
core/bindings/generate swift
cd core/bindings/swift && swift test
```

The script builds the core for a Mac, an iPhone, and the iPhone simulator, joins the three libraries and their C headers into `swift/RiffleCoreFFI.xcframework`, and puts the generated Swift under `swift/Sources/`. The package names the XCFramework as a binary target, so an app for any of the three depends on the package and on nothing else.

Where Xcode is installed and is not the selected developer directory, name it for each command by putting `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer` before it.

**Kotlin.** Needs Gradle and a Java 21 runtime. The tests run on the JVM against the library built for this computer, which the script copies into `kotlin/src/main/resources`:

```
core/bindings/generate kotlin
cd core/bindings/kotlin && gradle test
```

Where Java 21 is not the default, name it for the test by putting `JAVA_HOME=` and its home before `gradle`.

The script hands `kotlin/uniffi.toml` to the generator for Kotlin alone. It renames one thing: the variant `Value.Map` is `Value.TextMap` in Kotlin, since a variant named `Map` would hide Kotlin's own `Map` inside the class.

**The same bytes.** Each language's test runs every vector file in `core/contracts/`, and a test fails when a vector file is added that it does not run. It writes each file's results, as the core's writers wrote them, to `target/contracts/<language>/`, under the contract file's own path: one line for each vector, and for a vector that gives several results a JSON array of them. Every language's files must be Rust's bytes, numbers included:

```
cargo test -p riffle-core --test contracts
diff -r target/contracts/rust target/contracts/python
```

and the same for `wasm`, `swift`, and `kotlin`. The one difference is each result's stamp: `core/bindings/generate` stamps the builds it makes with the commit (see "Versions" below), while `cargo test` and the Python package build the core as it is, so CI blanks the stamps' `core_version` in copies of the files before it compares them.

**Sealed in one language, opened in another.** Each binding's test makes an account's keys, wraps the master key by every method, encrypts a row, and writes all of it as vectors to `target/contracts/sealed/<language>.jsonl`. Each then opens every file in that folder. Run the five tests once to write the files and once more, and every language has opened what every other sealed.

**Versions.** The core's version is written once, as the `version` of `core/bindings/Cargo.toml`. The Kotlin build reads it from there, and `core/bindings/generate` writes it into `wasm/package.json`. The version the core reports (`version()`, and the stamp of every result) is that version at the commit tagged `core/v<version>`, and `<version>-dev+<commit>` in anything `generate` builds at another commit. A Swift package takes its version from a tag, so the Swift package has none of its own.

## What each binding's tests run

| | Rust | Python | Browser (Node) | Swift | Kotlin |
| --- | --- | --- | --- | --- | --- |
| Every vector file, with the results written for the byte comparison | yes | yes | yes | yes | yes |
| The recognition index opened from its file, and loaded from its bytes | both | both | bytes | both | both |
| The fixture index built byte for byte | yes | yes | yes | yes | yes |
| What every other binding sealed | yes | yes | yes | yes | yes |
| The sample Arena log | yes | yes | yes | yes | yes |
| A round of sync against a local database | a file | a file | in memory | a file | a file |
| Operations applied together, all or none | a file | a file | in memory | a file | a file |
| Signing out leaves none of a person's values in the bytes left behind | a file, in the store's tests | no | in a stand-in for the browser's storage | no | no |
| A boolean given in a search dataset's row comes back as one | yes | yes | yes | yes | yes |
| Every search vector asked of one index of its game, equal to the one-shot `search`, and every order vector ordered by an index, equal to `order_items` | yes | yes | yes | yes | yes |
| Every resolve vector matched by an index of its release, built from the fixture or from the vector's tables, equal to the one-shot `resolve_list` | yes | yes | yes | yes | yes |
| Every collection vector matched by an index of its release, equal to the one-shot `match_collection`, and every import vector's steps taken through an index on a second database, equal step by step and row by row to `import_collection`, `rerun_import`, and `settle_import_row` | yes | yes | yes | yes | yes |
| Every win rate vector weighed by one `ResampledMatchups` of its matches, against one field or several, equal to `expected_win_rate` | yes | yes | yes | yes | yes |

## Measurements

The numbers below are from release builds on an Apple M4 Max, taking the best of seven rounds of 2,000 calls. They are a guide to the costs of each binding, not a test, and nothing checks that they still hold.

In Python a record is a frozen object that wraps the Rust value, and reading a field that is a list copies the list out each time. Bind it once (`entries = read.entries`) before a loop.

### Sizes

The whole core, with recognition, the cryptography, the local database, and sync:

| What | Bytes |
| --- | --- |
| Python wheel, macOS arm64 (stubs included) | 3,447,626 |
| The compiled module inside it | 8,274,768 |
| WebAssembly module | 3,689,725 |
| The same, gzip -9 | 1,305,469 |
| The same, brotli -q 11 | 967,956 |
| JavaScript around it | 170,515 (21,173 gzip) |
| UniFFI dynamic library, macOS arm64 | 6,258,016 |

Most of the size is SQLite, which is compiled into every binding. A page that needs only list text or search still loads all of it.

The XCFramework holds three static libraries with their symbols, so it is far larger on disk than what an app carries, which is what the linker keeps.

The WebAssembly build uses its own profile (`wasm`, optimised for size with `opt-level = "s"`). The least size (`"z"`) was tried and rejected: it saved 133 KB but made a search 15 to 20 % slower, which a search's 100 ms promise cannot spare. Binaryen's `wasm-opt -Os` was tried and dropped: it made the module 9 % smaller but 6 % larger compressed with gzip, which is what a browser downloads. The build names its source paths the same on every machine (`scripts/same-paths`), so a panic's message carries no machine's folders; only SQLite's C, which each machine compiles with its own clang, makes builds differ a little.

### Timings

| | Rust | Python, PyO3 | Python, UniFFI | Swift | Browser (Node) |
| --- | --- | --- | --- | --- | --- |
| Read a list of 100 lines | 36 µs | 36 µs | 410 µs | 390 µs | 148 µs |
| Read the 100 counts from the result | | 14 µs | 1.6 µs | 0.03 µs | 0.5 µs |
| Pass the 100 entries back in | 19 µs | 21 µs | 2,250 µs | 41 µs | 150 µs |
| Fold one name | 0.5 µs | 0.6 µs | 5.6 µs | 0.7 µs | 1.1 µs |
| Load | | 1.3 ms | 24 ms | | 1.3 ms |

A search over a whole release, 100,000 made-up printings of 33,334 items (`core/crates/query/benches/search.rs` for Rust):

| | Rust | Browser (Node) |
| --- | --- | --- |
| `SearchIndex.from_tables`: the tables in, joined, and folded | | 1.2 s |
| The index's `dataset()` out | | 0.73 s |
| Before `from_tables`: `search_dataset` from the three tables' rows | | 2.6 s |
| Before `from_tables`: build the `SearchIndex` from the joined rows | 0.26 s | 1.1 s |
| One search, asked of the index | 9 to 14 ms | 10 to 22 ms |
| Order the items it matched | | 0 to 17 ms |
| One search with the function `search`, every row given | | 1.1 s |
| Match one line of a list, asked of the index | | 0.01 ms |
| Match 100 lines, asked of the index | | 0.6 ms |
| Match one line with the function `resolve_list`, the collectible names and products given | | 108 ms |

Building from the tables takes 1.2 s in the browser, and giving back the dataset 0.73 s more, where joining the tables and then building from the joined rows took 3.7 s: the joined rows no longer cross out and back in. The index keeps every row's folded text end to end in one buffer, rather than a map and a string for each text of each row: that made building from the tables 0.6 s faster, every search about a quarter faster, and the module's memory after building 48 MiB smaller. The first search is still slower than later ones, and about 3 ms slower after `from_tables` than after the constructor, which a buffer laid out the same way for both does not change. Making the names and products ready to match lists against is about 40 ms of building from the tables, and 15 ms in Rust (25,000 names and 100,000 products); it leaves the module's memory after building the same size. Matching a list with the function sends every collectible name and product across each time, which is nearly all of its 108 ms: the index matches a line in a hundredth of a millisecond. In the browser most of building from joined rows is the rows crossing into the module (about 0.7 s), and the rest is folding their text. A value of a row is read by its kind: when the core tried each kind of value in turn, every kind it missed made a JavaScript error object, and building took 8.9 s.

Reading a list costs the same from Python through PyO3 as from Rust, because the result stays in Rust until a field is read. Through UniFFI every field of every entry is copied across when the call returns, which is where Swift's 390 µs goes. That is four microseconds a line, paid once for each paste.

### PyO3 or UniFFI for Python

Both were built from the same function list and ran the same vectors, so the comparison is of the generators alone.

| | PyO3 | UniFFI |
| --- | --- | --- |
| Read a list of 100 lines | 36 µs | 410 µs |
| Pass 100 entries back in | 21 µs | 2,250 µs |
| Fold one name | 0.6 µs | 5.6 µs |
| Load | 1.3 ms | 24 ms |
| What ships | one compiled module and a stub file | a dynamic library and 145 kB of generated Python that reaches it through `ctypes` |
| Types | stubs read out of the compiled library; a type checker caught a wrong assignment in a caller | annotations in the generated Python |
| One wheel for every Python version | yes | yes |

Python uses PyO3. The platform calls the core in bulk, once for each row of a load, and there a call that costs ten times as much, and a hundred times as much when records go in, decides it. UniFFI stays the generator for Swift and Kotlin, which PyO3 does not serve.

The cost of having both is small: the functions and the data are marked for each generator by the same two macros, and a function added to the list reaches every binding.

### What the tests do not cover

- **Phones.** The core is built for an iPhone and its simulator by `core/bindings/generate swift`, and for Android by `android/scripts/build-core`, but the bindings' tests run on macOS and on the JVM. The XCFramework holds Apple silicon libraries only, so it has no slice for an Intel Mac or an Intel simulator.
- **A browser.** The browser's tests run under Node. There the local database lives in memory, or, in one test, in a stand-in for the origin's private file system. A browser's own storage, and a passkey, are not tested here.
- **Windows.** No Python wheel or library is built for Windows.

### Notes for whoever builds on a binding

- Names are each language's own: `parse_list` in Python and the browser, `parseList` in Swift and Kotlin; `set_code` and `setCode`. Kotlin also renames one variant: `Value.Map` is `Value.TextMap` there.
- In the browser a function throws only when an argument is not the record it takes. In Python that is a `TypeError`. Neither is a result of the core.
- In the browser an absent optional field is `undefined` and an empty list may be absent, as in the JSON. In Python, Swift, and Kotlin every field is present, as `None` or `nil` or an empty list.
- Bytes cross as `bytes` in Python, a `Uint8Array` in the browser, `Data` in Swift, and a `ByteArray` in Kotlin. A record's field of bytes is a list of numbers in the browser.
- A sequence number or a count is a 64-bit number everywhere but the browser, where it is a JavaScript number and exact up to 2^53, as a field and as an argument. An argument that is not a whole number in that range is an error to catch.
- Keys, wrapped keys, and ciphertexts cross as text. A result named `opened` holds a secret in the clear: keep it in the platform's key store or in memory.
- SQLite is compiled into every binding, so an app needs no SQLite of its own for the local database, and should not link a second copy under the same symbol names.
- Each sync function takes the database's path and opens it for that one call. In the browser the database is in memory until the page calls `sync_keep_in_browser`, the one function that returns a promise and the one only the browser has. It keeps every database in the origin's private file system, where it outlasts the page. The browser lends that storage to SQLite only in a dedicated worker in a secure context, so the page runs the core in a worker to keep its database; anywhere else the result holds `store.unavailable` and the database stays in memory. Signing out removes the database from whichever storage holds it, and what is deleted from a database is overwritten first, so neither leaves a person's values behind. A recognition index is the one thing the core keeps between calls: it is loaded under a name and stays until it is unloaded. A search index and resampled matchups are the host's to keep, as objects, and the core keeps nothing of them.
- Swift's module is `RiffleCore`. Some record names are common words (`Row`, `Entry`, `Source`, `Check`); write `RiffleCore.Row` where another module has one.

## Licence

The core is free software under the GNU Affero General Public License, version 3 or any later version ([LICENSE](../../LICENSE)). [COPYING.stores](../../COPYING.stores) adds the permission, under section 7 of that licence, to distribute it through Apple's App Store and Google Play inside the apps.
