# Contributing to Riffle

Riffle is a personal project by Brandon M. Keltz. Anyone may report a problem or suggest an idea;
code changes come only from people he invites.

## Issues

Open an issue on [GitHub](https://github.com/riffletcg/riffle/issues/new/choose) for:

- **a bug:** a command that fails, crashes, or gives a wrong result;
- **wrong data:** a card, price, decklist, or other fact that doesn't match its source;
- **an idea:** something Riffle could do, or do better.

Each kind has a short form. Search the [open issues](https://github.com/riffletcg/riffle/issues)
first, and put one problem in each issue. For a bug, the most useful things are the exact command, what
you expected, what happened instead, and the full output, pasted as text rather than a screenshot. For
wrong data, name the card or list, the value Riffle shows, the value its source shows, and a link to
the source.

## Security problems

Don't open a public issue for a security problem. Report it privately: on GitHub, open the repository's
**Security** tab and choose **Report a vulnerability**.

## Pull requests

Pull requests are by invitation only: GitHub accepts them only from collaborators on the repository.
If you'd like to work on something, open an issue about it first.

You're welcome to fork Riffle and change your copy. It is licensed under the
[GNU Affero General Public License, version 3](LICENSE): if you run a changed version for other people
over a network, the license requires you to offer them its source code.

The apps, and the core and the engine they include (`ios/`, `android/`, `core/`, and `engine/`), are
distributed through Apple's App Store and Google Play, whose terms add restrictions the license alone
would not allow. [COPYING.stores](COPYING.stores) is the additional permission, under section 7 of the
license, that lets them be: Riffle's copyright holders permit conveying Riffle through those two stores
and will not pursue a violation that comes only from the stores' terms. The permission covers only
code whose authors grant it, so by contributing you grant it for your contribution, under the same
license as the rest. Code Riffle includes from others under their own licenses is not covered.

## For invited contributors

Set up as the [README](README.md#install) says. Its install writes the database's password into
`.env` and `~/.pgpass` and starts Postgres, which the tests use; from a clone made another way, the
same steps:

```sh
pw=$(openssl rand -hex 24)
printf '%s\n' "POSTGRES_PASSWORD=$pw" > .env
printf '%s\n' "localhost:5432:*:tcg:$pw" >> ~/.pgpass
chmod 600 ~/.pgpass
unset pw
riffle db up && riffle db upgrade
```

Every test runs with its own config and data folders and an unreachable database URL, so none can touch
real data. Tests marked `postgres` use a separate `tcg_test` database, recreated on every run; without
Postgres they skip, and the 90% coverage floor below then fails. The devcontainer
([GitHub Codespaces](README.md#github-codespaces)) has both.

Every change goes on its own branch and needs:

- tests for every new or changed line;
- an entry in [CHANGELOG.md](CHANGELOG.md) under **Unreleased**, or in the folder's own changelog where it has one;
- the checks of every folder it touches, [below](#checks-for-every-folder);
- for the platform, these checks passing, with test coverage of at least 90%:

```bash
uv sync --locked && RIFFLE_REQUIRE_POSTGRES=1 scripts/platform-tests --cov && uv run ruff check . && uv run ruff format --check . && uv run mypy src && uv run lint-imports && uv run sqlfluff lint src/riffle/build/transform
```

What each one checks:

- `scripts/platform-tests` runs every test, Hypothesis's property tests among them, in two halves at
  once. `--cov` measures line and branch coverage, listing the files with untested code.
  `RIFFLE_REQUIRE_POSTGRES=1` makes the database tests fail, rather than skip, when Postgres is not
  up. `uv run pytest PATH --no-cov` runs one file.
- `ruff check` and `ruff format --check` lint and format every Python file in the repository, the
  engine's scripts and the bindings' Python included, at ruff's default line length of 88.
- `mypy` checks the types of `src/`.
- `lint-imports` holds each of the platform's packages to its row of `tests/repo/names.toml`,
  through the import-linter contracts at the end of `pyproject.toml` (33 today), which
  `scripts/import-contracts.py` writes from that table. `tests/repo/test_imports.py` runs it with the
  suite as well, and [the imports page](docs/reference/imports.md) draws what each package imports.
- `sqlfluff lint` checks the build's SQL models; `pyproject.toml` gives the reason for each rule it
  leaves out.

CI runs ruff and mypy in its `lint` job and the tests, with the 90% floor, in `test-linux` against
Postgres, so the import contracts are checked there through the tests. CI does not yet run
`lint-imports` or `sqlfluff` on their own; the push hook below does. To hold a change's own lines to
the floor, against `main`, write the coverage report and run diff-cover, which fails when less than
90% of the lines and branches the change adds or edits are tested:

```bash
scripts/platform-tests --cov && uv run coverage xml && uv run diff-cover .coverage.xml --config-file pyproject.toml
```

A command keeps the contract in `src/riffle/cli/_contract.py`: it exits 0 when it did its work, 1
when the work failed, 2 when it was asked wrongly, and 3 when it ran and found nothing or a check
failed, and an error it can explain is one line on standard error, never a traceback.

Git hooks run the checks before your commits and pushes. Turn them on once per clone:

```bash
git config core.hooksPath .githooks
```

`pre-commit` runs ruff's lint and format checks over the whole repository, as CI does; `pre-push` runs
every check in the block above, with the 90% floor, and needs Postgres up (`riffle db up`), when the
branch changes a file the platform's tests read, and otherwise the repository's own checks and ruff.
The other folders' checks are not in the hooks.

A database change is a hand-written, numbered migration in `src/riffle/db/migrations/versions/`, with
the tables in `src/riffle/db/models.py` kept in step. A commit message has a title in the imperative
("Add …", "Fix …"), then plain prose wrapped at 72 columns: what was wrong, and what changes.

The platform's code is in `src/riffle/`, and the paths below are inside it unless they begin with `tests/`. Start
with a command in `cli/`, then follow its calls into operations (`ops/`), analysis, ingestion, or the
catalog (`store/`). `ops/sync.py` coordinates a full sync; `sync.py`, at the package's root, handles
deck analysis and generated notes against the catalog protocol. `tests/repo/test_layout.py` keeps three
rules about what imports what:

- `ops/sync.py` reports results through a small output protocol and progress steps, without importing
  the CLI or Typer.
- Metagame analysis imports `Event` and `MtgoDeck` from `models/metagame.py`, so it loads no ingestion
  or database code.
- Scheduler dispatch selects a backend; both backends depend on `ops/schedule/jobs.py`, and import
  neither the dispatch nor each other.

Two more hold, though no test checks them: `models/` has no database imports, and
`ops/schedule/jobs.py` never imports the backends.

A test goes under `tests/` in the folder named for the code it tests (`tests/cli/`, `tests/ingest/`,
`tests/ops/`); `tests/repo/` checks docs and repository policy.

## Checks for every folder

CI runs each of these on every push to `main`, in `.github/workflows/ci.yml`, and on a pull request
when it changes a file the check reads: `scripts/affected.py` names the paths each job reads, and its
test keeps that list and `ci.yml`'s jobs in step. A change to `.github/` runs every job. The
platform's tests run on Linux with every Python version each time, and on macOS with 3.14 alone; a
weekly run on `main` adds 3.12 and 3.13 there. Each command runs from the repository's root unless it says otherwise. The folders' own READMEs say what
each tool needs installed; the toolchains are Rust from `rust-toolchain.toml`, Node 24 and pnpm,
Java 21, and, for the Apple apps, Xcode.

### The platform

The checks above, which CI runs as that section says. `contracts/`, `curation/`, `docs/`, and `.githooks/` are checked by the
platform's tests too.

### The Rust workspace

Formatting and lints, for every crate at once. The companion's window builds its pages into the
program, so build them first (`pnpm build` in `companion/`):

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

### The core

The rule crates and their contract vectors:

```sh
cargo test -p 'riffle-core*'
```

The bindings' contract tests, in every language, each after `core/bindings/generate` has made its
package. Run the five twice: the first round writes what each language seals, and the second opens
what every other sealed. Each language's JSON for the list text vectors must then be the same bytes as
Rust's, which `cmp target/contracts/rust.jsonl target/contracts/<language>.jsonl` checks once
`RIFFLE_CONTRACT_OUT` named the file for each run. [The bindings' README](core/bindings/README.md)
says more.

```sh
core/bindings/generate wasm
core/bindings/generate swift
core/bindings/generate kotlin
cargo test -p riffle-core
uv run pytest core/bindings/python/tests --no-cov
node --test core/bindings/wasm/tests/
(cd core/bindings/swift && swift test)
android/gradlew -p core/bindings/kotlin test --rerun
```

### The engine

`write.py` must leave the engine's files unchanged; a change means a table was edited without
writing its files. The release build plays two strength tests: CI runs the search against random
play, and `strength.yml` runs the tree search against the search weekly.

```sh
python3 engine/scripts/write.py
git diff --exit-code -- engine
cargo test -p 'riffle-engine*'
cargo test --release -p riffle-engine-runner --test experiments -- --ignored
cargo build -p riffle-engine -p riffle-engine-mtg -p riffle-engine-fab -p riffle-engine-runner -p riffle-engine-parser --target wasm32-unknown-unknown
engine/bindings/generate
node --test engine/bindings/wasm/tests/
uv run python -m pytest engine/scripts/test_release.py --no-cov
```

The engine's Python is linted with the platform's, by `uv run ruff check .` from the root.

### The service

The tests need Postgres 17 or later: the local one `riffle db up` starts, or the one
`RIFFLE_SERVICE_TEST_POSTGRES` names. Without one, they say so and pass without running.
`prepare-queries --check` fails when a query's saved answer in an area's `.sqlx` is out of date.

```sh
cargo test -p 'riffle-service*'
cargo run -p riffle-service-testing --bin prepare-queries -- --check
```

### The website

It needs the core's and the engine's packages for the browser (`core/bindings/generate wasm` and
`engine/bindings/generate`). From `web/`, and `pnpm exec playwright install chromium` once before
the browser tests:

```sh
pnpm install
pnpm lint
pnpm check
pnpm test:unit
pnpm test:e2e
```

### The workers

From `workers/`:

```sh
pnpm install
pnpm lint
pnpm check
pnpm test
```

### The companion

On Linux the window needs WebKitGTK; the companion's README names the packages. From `companion/`:

```sh
pnpm install
pnpm build
pnpm lint
pnpm check
pnpm test
```

Then, from the repository's root:

```sh
cargo clippy -p riffle-companion -p riffle-companion-app --all-targets -- -D warnings
cargo test -p riffle-companion -p riffle-companion-app
```

### The iPhone and iPad app

On a Mac with Xcode, after `core/bindings/generate swift`, from `ios/`. The app is built for a
device without signing, and the last command checks that the built app can open no connection:

```sh
swift format lint --strict -r Sources Tests App scripts Package.swift
swift test
xcodebuild -project App/Riffle.xcodeproj -scheme Riffle -destination 'generic/platform=iOS' CODE_SIGNING_ALLOWED=NO build-for-testing
xcodebuild -project App/Riffle.xcodeproj -scheme Riffle -configuration Release -destination 'generic/platform=iOS' -derivedDataPath DerivedData CODE_SIGNING_ALLOWED=NO build
scripts/check-no-network.sh DerivedData/Build/Products/Release-iphoneos/Riffle.app
```

### The Android app

After `core/bindings/generate kotlin`, from `android/`. The scan flow's tests run on the JVM; the
app needs the Android SDK and NDK, set up as [its README](android/README.md#build-the-app) says:

```sh
./gradlew :scan:test
scripts/build-core
./gradlew :app:assembleDebug :app:assembleDebugAndroidTest
```

### The workflows

```sh
actionlint
```
