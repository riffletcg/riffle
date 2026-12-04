# The core's bindings

The core is Rust. Python, the browser, Swift, and Kotlin each call it through a generated binding, so a rule is written once and gives the same answer everywhere.

This folder holds one crate, `riffle-core` (`src/`), and one package for each host language. The crate is a list of functions. Each is one call into a rule crate with owned plain data in and out, and each is written once: the `python`, `uniffi`, and `wasm` features mark the same list for PyO3, for UniFFI (Swift and Kotlin), and for `wasm-bindgen`. The data's types are in `core/crates/api`, marked for the same three generators. No function here, and no generated package, holds logic.

| Folder | Package | Generator | Tested here |
| --- | --- | --- | --- |
| `python/` | the wheel `riffle-core`, imported as `riffle_core` | PyO3, built by maturin | yes |
| `wasm/` | the package `riffle-core` | `wasm-bindgen`, with TypeScript types from tsify | yes, under Node |
| `swift/` | the Swift package `RiffleCore` | UniFFI | yes, on macOS; built for iOS, not run there |
| `kotlin/` | a Gradle library | UniFFI | yes, on the JVM; built for Android by `android/scripts/build-core`, not run there |

## What may cross

Only plain data crosses: records, enumerations of names, strings, numbers, booleans, lists, and maps with string keys. Nothing with a lifetime, a generic parameter, a trait object, a pointer, a callback, or a handle to something that lives in Rust.

Three rules follow from that.

- **No errors cross.** Every function returns a result, and what is wrong is in the result's `problems` or `errors`, as codes with parameters. The words for a code are in `core/messages/`.
- **Exact numbers cross as text.** A probability is a fraction whose numerator and denominator are decimal strings, with the nearest double beside them, because no two of these languages share a big integer.
- **The order of a map's keys is not part of a result.** Where bytes matter, the core writes the JSON itself, with keys sorted (`list_text_to_json`).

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

**The same bytes.** Each binding's test also writes the core's JSON for every list text vector when `RIFFLE_CONTRACT_OUT` names a file, and the Rust test writes `target/contracts/rust.jsonl`. The files must be the same bytes:

```
cmp target/contracts/rust.jsonl target/contracts/python.jsonl
```

**Sealed in one language, opened in another.** Each binding's test makes an account's keys, wraps the master key by every method, encrypts a row, and writes all of it as vectors to `target/contracts/sealed/<language>.jsonl`. Each then opens every file in that folder. Run the four tests once to write the files and once more, and every language has opened what every other sealed.

## What each binding's tests run

| | Rust | Python | Browser (Node) | Swift | Kotlin |
| --- | --- | --- | --- | --- | --- |
| The list text vectors, and the same bytes as Rust | yes | yes | yes | yes | yes |
| The recognition vectors against the fixture index, and the index built byte for byte | yes | yes | yes | yes | yes |
| The printed text vectors | yes | yes | yes | yes | yes |
| The cryptography vectors | yes | yes | yes | yes | yes |
| What every other binding sealed | yes | yes | yes | yes | yes |
| The sample Arena log | yes | yes | yes | yes | yes |
| A round of sync against a local database | a file | a file | in memory | a file | a file |
| Operations applied together, all or none | a file | a file | in memory | a file | a file |
| Signing out leaves none of a person's values in the bytes left behind | a file, in the store's tests | no | in a stand-in for the browser's storage | no | no |
| A boolean given in a search dataset's row comes back as one | yes | yes | yes | yes | yes |
| The other vectors (resolving, formats, search, the search dataset, names, mathematics, photographs, calibration, the measures of lists, pairings) | yes | no | no | no | no |

## What the proof found

The proof put the list text parser, and the rest of the core with it, behind all four bindings and ran the same vectors through each. The numbers below are from release builds on an Apple M4 Max, taking the best of seven rounds of 2,000 calls.

### Results

- Python, the browser (under Node 26), and Swift each read all 28 list text vectors as the contract expects, and each wrote JSON that is byte for byte what Rust wrote.
- Python, the browser, and Swift each also ran the 13 recognition vectors and the 25 cryptography vectors, read the sample Arena log, ran the sync round against a local database, and opened what each of the other three and Rust had sealed.
- Kotlin was generated and was not compiled or run: this machine had Java and neither a Kotlin compiler nor Gradle. It has since been tested on the JVM, and runs every vector the other bindings run.
- Nothing that may not cross did. The generated Swift is structures, enumerations, and functions; the TypeScript is interfaces, string unions, and functions; the Python is classes with read-only fields, and functions. No binding exposes a class with behaviour, a callback, or an error type of the core's.
- One thing crosses in a way worth knowing. In Python a record is a frozen object that wraps the Rust value, and reading a field that is a list copies the list out each time. Bind it once (`entries = read.entries`) before a loop.

### Sizes

The whole core, with recognition, the cryptography, the local database, and sync:

| What | Bytes |
| --- | --- |
| Python wheel, macOS arm64 (stubs included) | 2,347,433 |
| The compiled module inside it | 5,324,256 |
| WebAssembly module | 2,364,199 |
| The same, gzip -9 | 930,357 |
| The same, brotli -q 11 | 724,432 |
| JavaScript around it | 66,332 (9,621 gzip) |
| UniFFI dynamic library, macOS arm64 | 4,260,416 |

Before the local database and the cryptography were added the WebAssembly module was 795,814 bytes (227,223 with brotli) and the wheel 784,950. Most of the growth is SQLite, which is compiled into every binding. A page that needs only list text or search still loads all of it; splitting the browser's module by feature has not been tried.

The XCFramework is 109 MB on disk, because it holds three static libraries with their symbols. An app carries what the linker keeps. That was 1,561,712 bytes for a stripped Swift command-line program that linked the core before these parts were added, and has not been measured since.

The WebAssembly build uses its own profile (`wasm`, optimised for size). Optimising for size harder (`opt-level = "z"`) saved about another 5% compressed. Running `wasm-opt -Os` over the module made the file 9% smaller and its compressed size 6% larger, so the script does not run it. Both were measured before the local database was added.

### Timings

| | Rust | Python, PyO3 | Python, UniFFI | Swift | Browser (Node) |
| --- | --- | --- | --- | --- | --- |
| Read a list of 100 lines | 36 µs | 36 µs | 410 µs | 390 µs | 148 µs |
| Read the 100 counts from the result | | 14 µs | 1.6 µs | 0.03 µs | 0.5 µs |
| Pass the 100 entries back in | 19 µs | 21 µs | 2,250 µs | 41 µs | 150 µs |
| Fold one name | 0.5 µs | 0.6 µs | 5.6 µs | 0.7 µs | 1.1 µs |
| Load | | 1.3 ms | 24 ms | | 1.3 ms |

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

### What could not be checked here

- **Android libraries.** No Android toolchain is installed, so the core was not built for any Android target.
- **iOS, running.** The core was built for an iPhone and for the simulator, and `xcodebuild` built the Swift package for both. Nothing was run on either: the tests ran on macOS, and this machine's Xcode had no simulator ready to start. The XCFramework holds Apple silicon libraries only, so it has no slice for an Intel Mac or an Intel simulator.
- **Swift tests without Xcode.** With Xcode's toolchain the tests passed on every one of ten runs. With the Command Line Tools' toolchain alone (Swift 6.4.2) about half of the runs failed to build the tests, with `plugin for module 'TestingMacros' not found`: on those runs the build did not tell the compiler where the testing macros are. Running the tests again gets past it, and the cause was not traced further.
- **A browser.** The WebAssembly module ran under Node, not in a browser, and not on a phone. Under Node the local database lives in memory, or, in one test, in a stand-in for the origin's private file system that keeps its files in memory. A browser's own storage has not been tried, and neither has a passkey.
- **Linux and Windows wheels.** Only the macOS arm64 wheel was built.

### Notes for whoever builds on a binding

- Names are each language's own: `parse_list` in Python and the browser, `parseList` in Swift and Kotlin; `set_code` and `setCode`. Kotlin also renames one variant: `Value.Map` is `Value.TextMap` there.
- In the browser a function throws only when an argument is not the record it takes. In Python that is a `TypeError`. Neither is a result of the core.
- In the browser an absent optional field is `undefined` and an empty list may be absent, as in the JSON. In Python, Swift, and Kotlin every field is present, as `None` or `nil` or an empty list.
- Bytes cross as `bytes` in Python, a `Uint8Array` in the browser, `Data` in Swift, and a `ByteArray` in Kotlin. A record's field of bytes is a list of numbers in the browser.
- A sequence number or a count is a 64-bit number everywhere but the browser, where it is a JavaScript number and exact up to 2^53, as a field and as an argument. An argument that is not a whole number in that range is an error to catch.
- Keys, wrapped keys, and ciphertexts cross as text. A result named `opened` holds a secret in the clear: keep it in the platform's key store or in memory.
- SQLite is compiled into every binding, so an app needs no SQLite of its own for the local database, and should not link a second copy under the same symbol names.
- Each sync function takes the database's path and opens it for that one call. In the browser the database is in memory until the page calls `sync_keep_in_browser`, the one function that returns a promise and the one only the browser has. It keeps every database in the origin's private file system, where it outlasts the page. The browser lends that storage to SQLite only in a dedicated worker in a secure context, so the page runs the core in a worker to keep its database; anywhere else the result holds `store.unavailable` and the database stays in memory. Signing out removes the database from whichever storage holds it, and what is deleted from a database is overwritten first, so neither leaves a person's values behind. A recognition index is the one thing the core keeps between calls: it is loaded under a name and stays until it is unloaded.
- Swift's module is `RiffleCore`. Some record names are common words (`Row`, `Entry`, `Source`, `Check`); write `RiffleCore.Row` where another module has one.
