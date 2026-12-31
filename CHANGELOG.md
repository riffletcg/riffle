# Changelog

All notable changes, newest first. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
versions follow [Semantic Versioning](https://semver.org/) (0.x: anything may change at a minor bump).
Work in progress goes under **Unreleased** and moves into a version heading at release time.

## [Unreleased]

### Added
- `riffle cutover shadow`, run daily by the `shadow` job: it reads in the day's exchanges the earlier collectors recorded, compares each feed's publications with what the earlier system kept, by SHA-256, and writes the evidence `riffle cutover status` reads; intended differences are listed in `cutover/expected.toml` with a reason and a date.
- The website, under `web/`: a SvelteKit app in TypeScript that a Cloudflare Worker renders, every page on the server and working with JavaScript off. Its own changes are in `web/CHANGELOG.md`.
- A test build of a card scanner for Flesh and Blood on the iPhone, under `ios/`: it saves what it scans on the phone, opens no network connection, and exports the list as `collection.csv`. Its own changes are in `ios/CHANGELOG.md`.
- The service behind the apps and the website, under `service/`: one Rust program, `riffle-service`, over one Postgres, divided into areas, each with its part of the API. Its own changes, and its API's, are in `service/CHANGELOG.md`.
- A desktop companion, under `companion/`: it follows a game client's log, reads it with the core's reader, keeps the person's matches, decks, drafts, ranks, and collection on that computer, and shows what they add up to. Its own changes are in `companion/CHANGELOG.md`.
- The Android app, under `android/`: the scan flow in a `scan` module, tested on the JVM against the core's Kotlin binding, and a Compose, CameraX, and ML Kit app that saves through the core's local database. The app has not been compiled yet. Its own changes are in `android/CHANGELOG.md`.
- CI runs every folder's checks on each pull request and on `main`: the Rust workspace's formatting, lints, and tests, the browser builds, the core's binding contract tests in Rust, Python, the browser, Swift, and Kotlin, the engine's scenarios and properties, the service against Postgres, the website, the companion, the workers, the iPhone and iPad app, and the Android app compiled against its SDK. Every action is pinned by commit, and Renovate updates the crates, the pnpm packages, Gradle, Swift packages, and the actions. The browser builds name their source paths the same on every machine, so a build holds no machine's folders; the engine's binding tests and a licence check of the store builds run too; and the platform's job runs import-linter, SQLFluff, and diff-cover, which the pre-push hook also runs. A weekly workflow measures the engine's playing strength.
- OpenSSF Scorecard, dependency review, and ClusterFuzzLite fuzzing of the core's and the engine's parsers, on pull requests and weekly.
- A release workflow, `release.yml`, run by hand, that holds no publishing token: it checks a staged release, signs it keylessly with the workflow's own identity, the one readers trust, attests the release's `provenance.intoto.json`, and returns the signatures for the build machine to publish. A deposit is signed from the release tag its build ran from, in the owner-approved environment; releases on `latest` and `private`, and the indexes, are signed from `main`. With `signer = "workflow"` in `[release]`, the build machine signs nothing: it stages each index under its SHA-256 in the `staging` bucket, has the workflow sign it through `gh`, and publishes a release only once the workflow's signatures are in its folder; a deposit refused for missing signatures keeps its draft and DOI. The attestation is listed in the manifest's `signatures` and published beside it, and `riffle release read` checks that it holds that exact statement and reports the git ref the workflow signed from as `ref` in `--json`. A release's README gives the `cosign verify-blob` command with `--certificate-identity-regexp` and the pattern quoted for a shell.
- Scryfall's migrations, a page at a time, and its bulk file of rulings are collected, so the build's staging models for both have captures to read.
- Each source whose publishes cannot be asked again lists the feeds the second capture covers: Scryfall, tcgcsv, MTGJSON's catalog files, Card Kingdom, Mana Pool, and Cardmarket.
- A release gates a table that names each row's source (`sourced_by`) a row at a time, and the tables that follow it by key: the metagame release carries only the rows of sources whose terms allow it and names a source kept internal nowhere.
- `metagame.card_performance`: how each card does in games people chose to share, with each cell's sample, Wilson interval, contributors, and largest contributor's share; a release publishes only the cells enough contributors make up. It is built empty until a feed carries the cards seen in a shared game.
- A metagame release has a file of rows for each list (`lists/<list_id>.json`), holding its lines with each card's type line, cost, and mana value (`metagame.list_cards`), and for each event (`events/<event_id>.json`), holding its games (`metagame.match_games` gains `event_id`), and `metagame.archetypes` gains `event_id`; a source the gate leaves out gets no file. `metagame.matches.result` is checked to be `a`, `b`, or `draw`.
- `riffle.lists`: the owner's list files, the lists a build keeps, and list files read through the core's parser, matcher, and format check, with each problem in words from the core's messages; `riffle lists show` and `riffle lists write` (Moxfield, ManaBox, Magic Online, Arena, and TCGplayer forms). Reading many lists against one release, as `riffle lists` and the legality summary do, prepares the release's names and printings once a process.
- `riffle analysis run NAME`: each analysis writes its tables, charts, a README with its decisions and sources, and a run record to a folder of its own, reads the build only, and runs over the owner's lists, the published lists, or a folder of list files; `riffle analysis list`, `verify`, and `pin` go with it.
- Analyses: `mana-base` (the exact chance each list's lands cast its spells on curve, and the best split of the same lands), `mulligan` (the exact London mulligan by backward induction, with a seeded Monte Carlo check), `legality`, `pricing`, `ownership`, `metagame` (each card's and archetype's share with its Wilson interval), `colours`, and `gap-replay` (a far-only check schedule replayed on each feed's publishes from the build manifests).
- List measures and the analyses that use them: `similarity`, `distance` (swaps, a rarity-weighted distance, and a chance line learned from curveball shuffles of each format's lists), `merge` (the fewest base decks that hold every list within r swaps, solved exactly with HiGHS), `core-and-flex`, and `shape`.
- `riffle.notes` and `riffle notes write`: a page for each of the owner's lists, each card linked, and each format, written only into Riffle's own folders, rewritten only when its content changes, and pruned when stale.
- `riffle cutover`: what each reader of the earlier system and each source's collector waits on before it moves (parity per feed, counted in clean publishes at the feed's own cadence), a reader's move once it waits on nothing, and a collector's move or its way back as one step that changes the earlier system's skip list and the installed collectors together.
- Riffle's domain is riffle.gg: the website, the API at `api.riffle.gg`, the data at `data.riffle.gg`, and the addresses `support@riffle.gg` and `legal@riffle.gg`. riffletcg.gg redirects to it, and riffle.gg itself serves the website alone: the project page that was in `docs/` is removed, and `docs/` keeps the how-to and reference pages, read on GitHub.
- Each product is released from its own tag (`v*`, `core/v*`, `engine/v*`, `service/v*`, `web/v*`, `companion/v*`, and `workers/v*`), with attested files on a GitHub Release whose notes are its section of the product's changelog; the platform's and the service's images go to `ghcr.io/riffletcg/riffle` and `ghcr.io/riffletcg/riffle-service`, attested. The platform's image, built from `Containerfile`, runs a build that a release can name, and `contracts/keys/README.md` lists the identities that sign Riffle's releases.
- `catalog.sets` has a `card_count` column: the distinct collector numbers among the set's current printings, empty where the catalog holds none. It is an additive, minor schema change.
- The metagame release gains `archetype_counts`, `archetype_matchups`, `archetype_cards`, and `archetype_card_copies`: each archetype's lists, players, best finish, matchups (mirrors included), and cards by lists and copies, per source and format over the last 30, 90, and 365 days and over every event. Each row names its source and is released only where that source's rows are.
- Rules documents from each game's publisher (Magic's from Wizards of the Coast, Flesh and Blood's from Legend Story Studios), handed over by hand with `riffle captures add --url`, as the how-to says. Plain-text comprehensive rules are read into numbered sections and a glossary (`catalog.glossary_terms`, each term with the section that defines it), and PDF documents into their outline's headings, with pypdf in the `build` extra; `documents` gains `source` and `document_sections` gains `position`. A release holds a document's text only where the source's rights-register row sets `text_released = true`, and otherwise keeps the headings and the publisher's link. Both sources are held until their terms are recorded. Magic and Flesh and Blood have the `rules` capability, and the quality gate `document_unread` warns.
- The private `players` release (`players` and `player_sources`) on the private channel. A source's definition may give its `profile_url`, its own name (`title`), and the games its results are of (`games`), the last two required where it sets `profile_url`, and `player_sources` carries all three to the service.
- Living Legend points in curation, from which the engine refuses a retired Flesh and Blood hero, and `COPYING.stores`, the permission to distribute the apps through app stores.
- The recognition build makes indexes by `card-dct256-1`, the core's portable fingerprint, when a game's `[recognition]` table names it: each cached picture is decoded with Pillow, which the `build` extra adds, and fingerprinted by its own corners, so one index serves the phones and the web. `exact-bytes-1` stays the default.
- The iPhone and Android scanners share one ledger, one CSV writer, and their settings, in the core's `riffle-core-scan`, and recognise photographs of cards alike: the core makes the fingerprint `card-dct256-1` from a card's pixels and corners, the same on every platform, so one recognition index serves both phones. The Android app matches the iPhone app: export, first-run, settings, About, hand entry, Material 3 light and dark, TalkBack, and every word in string resources.
- The iPhone, iPad, Android, and desktop companion icons all show the Riffle mark, purple and orange split arches, drawn from the website's favicon by one script, `scripts/brand/icons.py`. The iPhone and iPad icon has dark and tinted versions; the Android icon is adaptive, with a monochrome layer for themed icons, and is also the splash screen's icon; the companion's macOS icon sits on a rounded tile, as macOS icons do; and the iPhone app's asset catalog has the colour sets AccentColor, Brand, and LaunchBackground.
- Every released dataset has a datasheet, the behaviours and the private players datasets among them, and a test checks that each has one. The documentation has an index and a page of decisions.
- `--json` on every command that reads, which then prints one JSON document and nothing else: `status`, `check`, `mtgo status`, `schedule show`, `legal`, `decks`, `own`, `price`, `compare`, `similar`, `card`, `meta cards`, `meta decks`, `prices log`, `db status`, and `build manifest` among them. Without `--json`, `build manifest` prints a summary.

### Added
- The `market` dataset: prices by product, finish, language, condition, vendor, market, currency, and day from tcgcsv, Cardmarket's price guide, Card Kingdom, Mana Pool, GoatBots (with its yearly archives as history), MTGJSON, and the prices Scryfall carries. A price is dated by the day on its source's own clock and kept in the currency its vendor uses, never converted; buy and sell prices are kept apart, and Magic Online's prices are their own market. A price of zero is left out, and each source's ids that match no product are counted in the build's manifest. Vendors, currencies, and condition scales come from `curation/`; exchange rates, graded prices, graders, grade populations, and crafting costs are built empty until a source fills them.
- The `metagame` dataset: events, deck lists, their lines, and archetype labels from mtgo.com's event pages, each line resolved to a card through the core's list reader. A player is a keyed pseudonym made with the key in `RIFFLE_PSEUDONYM_KEY`, never a handle; without the key no list names a player. Every row names its source, and a source curation marks `internal_only` is one a release leaves out.
- The `search` dataset: the items, printings, and names in the form the core's search reads on a device, with legalities, tags, and each printing's newest lowest price from sources that may be published. A printing carries what `collection.csv` names a printing by, Flesh and Blood's card id, edition, and art variation, so a collection exported from the website can be imported again, and Magic's frame, border, and promo as Scryfall gives them, so imported lots and the website can tell printings apart; other games leave those empty.
- The `private` dataset, built only on request with `riffle build run private`, alone, over the build served now: the owner's holdings, binders, and places from his collection's exports, a ledger of what changed between exports, following the core's sync contract (a line's `acquired_in`, `basis_home`, `home_currency`, `rate`, `rate_source`, and `rate_date`, and a transaction's `scan_id`, `import_id`, and `inferred`; money stated on every line of a transaction or on none, summing to zero in each currency, with home-currency amounts carrying their basis), in which one export a day is read and a mixed day is split into a transfer and a priced acquire, both marked `inferred`, his list files read through the core's list reader, and the players behind the pseudonyms. No release and no schema file can hold it. `riffle.collection` reads it: `holdings`, `value` at a build's prices in one currency, and `ledger`, and `gains`, the owner's gains and losses through the core's `ledger_gains`. A build holds the private dataset when the core's ledger rule refuses one of its transactions (the gate `ledger_refused`).
- `riffle.pipeline`, behind the new `pipeline` extra (Dagster): the parse, the public and private builds, the weekly verification, the copy to the Mac, the picture fetch, and the recognition index as plain functions the CLI can also call, each run written to the job log. The picture fetch asks every source whose definition says it serves pictures, and each game's recognition index is kept in the build it was made from, under `recognition/<game>.index`. Only this package imports Dagster.
- Schema files for every released table of the four public datasets under `contracts/tables/`.
- Flesh and Blood's catalog from the card data set, held until its terms are recorded.
- Star Wars: Legion's units, profiles, options, costs, and kits from a held source.
- Warhammer 40,000's formats.
- A source can be `held`, which stops any collector asking it.
- Seed checks hold a game's catalog before its ids are minted (the `seeds_in_doubt` gate).
- `riffle.pictures`: a private picture cache, which is never captured or released.
- `riffle.build.recognition`: a game's recognition index for the core, with a named fingerprint method.
- A how-to: add a game.
- `riffle release stage`, `publish`, `external`, `read`, `list`, `rehearse`, `check`, and `withdraw`: signed dataset releases on the latest, deposit (with a Zenodo DOI), and private channels, with a signed index that expires. `riffle release check` (and `scripts/release-check.py`) checks a staged release before it is published: its manifest and checksums, files outside the checksums, the rights gate's result, the 1 GB budget of one release set, and that it holds no picture or link into the picture cache; staging refuses such a release, and publishing runs the same check before it signs anything. `riffle release withdraw` marks a published version withdrawn in the signed index, with its reason and any successor, and readers refuse it, naming both. A release names the code, the platform, and the lockfile its build's manifest records, and a build with no tag at its commit is never released. Whether a cell of consented rows may be published is one rule, `riffle.curation.Quality.publishable`, for a release and for an analysis alike.
- The release manifest and release index contracts, and the software's `CITATION.cff`, at the repository's root. The wheel carries `contracts/` inside the package, so an installed copy reads a release's contract without the checkout.
- How-to pages for publishing a release and for verifying one.
- A description of each released dataset in `curation/datasets/`, which every release carries.

### Changed
- A pull request runs only the CI jobs its change needs, by the files it changes, as `scripts/affected.py` names them; a push to `main` still runs every job, and `CI passed` fails when a job the change needed did not succeed. Coverage is measured once, on Python 3.14 on Linux, where coverage.py traces cheaply, and the other five Python runs go without it: with it, the 3.12 run took 38 minutes to 3.14's 15. The push hook runs the Python platform's checks only when the branch changes a file they read.
- CI finishes sooner. The Python platform's tests run as two halves at once, in CI and in the push hook, through `scripts/platform-tests`. The engine's bindings and its strength test are built without the shipped build's link-time optimisation, which took most of the bindings job's 57 minutes. The tree search's strength test, 20 minutes long and within chance at the size CI ran, is left to its weekly run.
- The weekly strength run gives a result: it needed ten to twelve hours and was stopped at the six a job may run, so six jobs now play a part of its games each and a last one adds up their wins.
- The source `consented` reads what the service serves: its two feeds, `/v1/lists/consented` and `/v1/play/consented`, a page of 100 rows at a time from the first page to the last, each page asked with the read-only token in `RIFFLE_CONSENTED_TOKEN`. It stays held until a collector holds the token. Shared lists and results reach the staging models `stg_consented__lists__v1` and `stg_consented__match_results__v1`, and `int_metagame__shared_games` holds the results of the reading the store keeps whole, so a contributor's rows drop out of the next build once they stop sharing them or erase their account. A page with no rows is kept, since it says no one shares anything now.
- Once a run has read a consented feed to its last page, the capture store deletes every older page of it: each record with the request that asked for it, its index line, the answers its attempts kept in the exchange log, the rows a build parsed from it, and torn bytes set aside beside the source's files. The attempt lines stay and name no record. A run that stops short keeps the reading before it and says so. Only the consented source's captures are ever deleted: the writer refuses any other. Its bodies are kept whole rather than as revisits, and its index is left out of the daily digest, since pruning shortens it.
- The platform's tests run on macOS with Python 3.14 alone for a change, and with 3.12 and 3.13 too in a weekly run of every CI job, since GitHub is often short of macOS machines and cancels the jobs it finds none for. Linux still tests every version on every change.
- A request's `Authorization` header is sent and never recorded: the request kept with an answer says `withheld` in its place.
- The list analyses take the swaps between lists, a list's shape, and the distance between shapes from the shared core; their outputs are unchanged.
- A list's lines are matched only to the items the core's search dataset names collectible, so the platform no longer reads the search items a second time.
- `tests/repo/test_hooks.py` holds the pre-push hook to the Python platform's CI jobs only, and the publishing how-to describes the release workflow: the staging bucket, the environments, and the ref each release is signed from. Making buckets and tokens is in the private runbook.
- `units` gains `role`.
- The iPhone app decides every scan with the core's recognition index through the Swift binding.
- A game's recognition index is kept with `printings.json` in a folder of its own, `builds/<build>/recognition/<game>/`, under the names the apps load. Each game names its printings' labels under `[recognition.labels]`, Magic's frame, border, and promo among them, and Magic gains unmeasured `[recognition]` numbers. The core writes `printings.json`, so it names each printing's item (`item_id`) and leaves out empty fields. `recognition.path` is now `recognition.folder`.
- A release's per-item files hold the item's printings, products, and game printing rows, and each set's file its printings; `catalog.printings` gains `set_id`. The market release's `items/<item_id>.json` holds the prices of the item's printings from the newest day each has.
- The behaviours release keeps its coverage per game and records each item's face, whether it was carried, its parser version, and the lines its parser left unread; an item that needs an engine change counts on no rung of the coverage.
- `search.search_items` gains Flesh and Blood's `pitch`, `classes`, and `talents`, and `search.search_names` gains `qualifier`, a card's pitch colour, as the core's search fields expect.
- The search dataset's rows, the `exact-bytes-1` fingerprint, and the Wilson interval come from the core, so each is written once.
- `riffle jobs install` installs a source's collector only once it has moved, while the move from the earlier system is under way.
- `riffle.collection` gains `newest` and `cheapest`, the one rule for a card's price that the pricing analysis and the notes share.
- Ruff runs a stricter rule set (docstrings, security, pathlib, and absolute imports) with one line limit of 88 for lint and format alike, and mypy runs in strict mode; `src` and `tests` are clean under both. Import rules are checked by import-linter, with contracts generated from `tests/repo/names.toml`, and `docs/reference/imports.md` draws the real import graph and is checked to be current. The layout test fails a package without a docstring.
- Property tests with Hypothesis cover ids, canonical JSON, times, versions, run names, and list round trips; SQLFluff lints the dbt project, whose models follow its rules; and diff-cover requires 90% coverage of changed lines.
- CONTRIBUTING lists the platform's checks as the hooks run them.
- A problem's words come from the core's own `message`; a code the core has no words for is shown as the code alone.
- Commands that find nothing or fail a check exit 3, and so does a bad `[release]` config. `config.toml` is read in one place: a config that isn't TOML is reported as "is not TOML", and one that can't be read ends any command in one line naming the file and line. Every error Riffle can explain (an unknown deck, a note that isn't UTF-8, a missing export, `-o` into a missing folder, a damaged stored event, missing `[release]` keys, or no Zenodo token) ends the command in one line with its exit code, never a traceback.
- Help and errors are plain text, so bracketed text in help is shown; every command's summary says what it does, and each earlier command names its replacement. Options take one shape: `--out`/`-o` for a file written, `-f` for a format, and every value chosen from a list refused in one way.
- Sources and the earlier commands send `riffle/<version> (+https://github.com/riffletcg/riffle)` as their User-Agent.
- Files are written through a hidden `.<name>.<pid>.part` temporary file, which is synced before it takes the file's place, and the folder after; a failed write leaves no `.part` file, and `riffle db backup` prunes leftovers of both kinds. The earlier collectors' files (`riffle.files.replacing`, `riffle.runs.writing`) and parsed captures are written so too.
- The earlier collectors' lock files are no longer emptied when opened; each names the process that holds it.
- The MTGO trickle writes its times with `Z` for UTC, as the rest of Riffle does; `+00:00` is still read.
- Each package's own copies of the shared helpers now call those in `riffle.common`. `riffle.__version__` comes from the installed package's metadata. A missing jobs table reads "is missing", an unreadable secret file raises `Unreadable`, and a curation file that isn't UTF-8 reads "cannot be read".
- Durations from 10 to 60 seconds read "20s", not "20.0s", and a release diff's row counts have thousands commas. Buy lines are read in path order, and a missing aliases file raises `Unreadable`.
- Rules documents are read in `riffle.sources` without importing the capture store, so the package keeps its place below it.

### Deprecated
- `[jobs] notify` and `notify_file`; use `notify_url` and `notify_url_file`.

### Added
- A capture store, `riffle.captures`, beside today's store. Everything a source serves is kept as it came: each answer is a WARC record with the request that asked for it, the status line, the headers, and the body as served, under `captures/`, `captures-private/`, or `captures-owner/` in the data directory, written through one writer under the source's lock. Beside the records are a CDXJ index of them, a log line for every attempt whatever it came to, each source's collector state under `state/<source>/`, and a daily digest of the index under `digests/`. `riffle captures collect <source>` asks each feed that is due through the source's provider, honours its pace, its budget, its pauses, and its robots.txt, and records one of seven outcomes for each attempt; `list`, `read`, and `attempts` read the store; `add <file> <source>` keeps a file you hand over; `fsck` checks every record against its digest and the index against the records, and `--repair` mends what can be mended without losing anything; `digest` writes a day's digest and `digest --check` checks them. A digest is not signed by Riffle: signing needs your own sign-in, and the digest says whether a signature stands beside it. These commands exit 0 on success, 1 when the work failed, 2 on a usage error, and 3 when a check found something; each that reads takes `--json`, and each takes `--data-dir`. Today's commands are unchanged.
- Every answer that keeps no capture (an error with its body, a throttle, a 304, an answer cut short) is kept whole with its request in the store's exchange log, and its attempt line names it; `captures.answer(attempt)` reads it back, and fsck checks it.
- A conditional request is sent only while the ETag's body is the feed's last capture, so a 304 always stands for bytes the store holds; `etags.json` keeps each ETag with its body's SHA-256.
- A gzip file or body of several members is read whole, and anything after its last member is refused. Bytes cut off a record file twice in one second are both kept beside it.

### Added
- Read the earlier collectors' recorded exchanges into the capture store. `riffle captures ingest <source> --day <day>` reads one day of the folder `exchanges` names (or `--from <folder>`) and keeps each exchange as the one that was served, with the recorder's own SHA-256, once however often the day is read in; the attempt line says which recorded file it came from.

### Added
- Bring today's data directory into the capture store. `riffle captures migrate <folder>` matches every file under the folder against a table of rules and gives each a fate: written as a record with its original times, written as attempt lines, carried into `state/<source>/migrated/`, left in the old folder with the reason, or not kept with the reason. A list kept as a base and its differences is rebuilt and checked against the SHA-256 the old log recorded. Nothing is written while any file has no rule, or while the folder differs from a `sha256sum` listing given with `--listing`; the folder is only read, and a second run writes nothing twice. No old state file is turned into one the new collectors read.

### Added
- The build, `riffle.build`, behind the new `build` extra (DuckDB, PyArrow, and dbt): one driver that turns the capture store into tables. `riffle build run` parses each capture once into rows kept under `parsed/` by its digest and the parser's version, and refuses by name a capture whose shape fits no version of the model that reads it; chooses a build's captures by their identity, leaving out the ones `curation/exclusions/` sets aside; loads curation; runs the dbt project in `src/riffle/build/transform/` in process; and writes every released table as Parquet under `builds/<time>-<commit>/<dataset>/` with pinned writer settings, so the same captures, code, curation, and engine give the same bytes. Each table has two digests, of its file and of its rows, in a manifest that also names every capture read, the code by its full commit and the tag at it, the platform, the lockfile's digest, the engine's versions, the writer's settings, and what each quality gate found; the manifest's schema is `contracts/build-manifest.schema.json`. Every dbt test names a gate of `curation/quality.toml`: a gate at `hold` that finds something holds its dataset on the build before, and `builds/current` moves once a build, for the datasets that passed. `riffle build verify <build>` makes a kept build again and compares both digests; `riffle build step duckdb==<version> --venv <folder>` makes it again in a second environment with libraries of the engine at other versions; `list`, `manifest`, `read`, and `parse` read what is kept. Ids are UUIDv5 values of a source's own id, computed by `riffle.build.identity`, and a game's file in `curation/games/` declares what is built for it: a capability it does not declare is refused by name.
- Magic's catalog, built from Scryfall's bulk file, sets, migrations, and rulings, with MTGJSON, tcgcsv, and Cardmarket adding what each knows: 51 tables of the `catalog` dataset, among them items, cards and their faces, products with the markets each is sold in (paper, Magic Online, and Arena), printings and their printed faces, illustrations, sets, relations, sealed products with their contents and booster sheets, external ids, merges, legalities by format and market, and the history of each card's text and legality. An id lasts through a rename, a record folded into another, a record split in two, and a source changing its own id. Each table has a dbt contract and tests, and its schema file under `contracts/tables/` is generated from the contract by `riffle build contracts`; `--check` fails when one has drifted. Tables no source of Magic's fills are built empty.
- `riffle build compare` sets the catalog's `legalities` table beside today's `riffle legal` answers for every card and format and counts what is missing, extra, and changed, with missing cards and missing formats apart; `--key <file>` checks a hand-written answer key in both. It exits 3 unless every count is zero and every answer is right.

### Added
- `riffle jobs`: a table of timer jobs, and one path every run takes, with a job log. `riffle jobs install` writes the systemd and launchd units from the table, and `install --check` says where the installed ones differ; `riffle jobs status` reads how the machine stands from files alone; a run tells a hosted monitor how it ended, and a failed one sends a notice, once for each run of failures.

### Added
- Backups with restic to every copy the settings name: `riffle jobs backup` takes them, `riffle jobs snapshots` lists them, `riffle jobs restore` restores a named one into an empty folder and proves the store in it, and `riffle jobs drill` does the same with a copy's newest and writes down how it went.

### Added
- A second capture: a Cloudflare Worker under `workers/second-capture/` asks a feed only when the collecting machine has missed it, and `riffle captures reconcile` brings what it kept into the capture store.

### Added
- `riffle captures sizes`: each source's bytes a day and a year, as kept, as served, and after decoding. A prober Worker under `workers/prober/` asks the service's health address from outside it and tells the hosted monitor each time the answer is good. The Workers' own changes are in `workers/CHANGELOG.md`.

### Added
- The rules engine, in Rust under `engine/`: experiments whose estimates are checked against exact values, a behaviour language for a card's rules, and goldfish games over a stated subset of Magic's rules. Its own changes are in `engine/CHANGELOG.md`.

### Added
- The shared core gains card recognition, key handling, a local store, sync, and a reader of Arena's log. A rank's class is `rank_class` in Python, Swift, and Kotlin, where `class` is a keyword, and `class` in JSON and in the browser's types.

### Added
- The shared core, in Rust under `core/`: list text read and written, format checking, the search language, exact probability, and card names, each usable from Python, WebAssembly, Swift, and Kotlin through the bindings in `core/bindings/`. The Python package, `riffle-core`, is built from the checkout and installed by the new `analysis` extra. Its own changes are in `core/CHANGELOG.md`.

### Added
- `riffle.common`: the one clock, the data directory and its layout, atomic and appended writes, synced files, reading text, lines, and TOML, setting a damaged file aside, one lock per job and written directory, which may wait for it, the installed version, the WUBRG order of colours, SHA-256 and canonical JSON, a progress tracker, errors whose messages are fit to show, and telemetry through the OpenTelemetry API. It imports nothing else of Riffle.

### Added
- `riffle.sources`: every source behind one of two shapes, a feed source or a queue source, built from its definition. A provider asks through one client and reads the answer; it never writes. The client refuses a host the definition does not name, follows no redirect, bounds every answer in size and time, and hands back the whole exchange; pace, budgets, pauses, robots.txt, and the cadence each feed is asked at are the same code for every source.

### Added
- `riffle.curation`, and the `curation/` folder at the top of the repository: everything a person decides about the data is a versioned TOML file there (the games, their formats, the currencies and vendors, each source's definition, aliases, and the quality gates), and this package is the one reader of those files. A file that is damaged or not of its shape is refused with an error that names it.

### Added
- A run record and a statistics convention for analyses. `riffle.analysis.run_record` writes one record per run as an RO-Crate metadata file: what ran at which version, what it read by digest, and every file it wrote with its SHA-256. `riffle.analysis.statistics` states every estimate with its sample size, a 95 % interval (the Wilson score interval for a proportion, a percentile bootstrap otherwise), and the method that gave it.

### Added
- `docs/reference/test-map.md`: for every test file of today's suite, the new package that takes its checks over, or that the file is dropped and why.

### Added
- Keep every exchange with a source as it was served. With `exchanges = "<folder>"` in the config, each answer a collector gets is kept under `<folder>/<source>/<day>/`: the body byte for byte as it came, before any unpacking, so a list served gzipped is kept gzipped, and beside it a `.json` file with the request, the status line, the headers in the order sent, and the body's size and SHA-256. An error's answer (a 304, a 404, a 429) is kept like any other, and a body the collector hung up on, or that broke off, is marked as not whole. `riffle.exchanges.read` reads them back, and a test fetches a recorded run again from the record alone. Without the setting nothing is kept; with it the collectors send the same requests and write the same files as without. An exchange that can't be written fails a step named `<source> exchanges`, never the fetch. Three things are the HTTP library's and are not kept as sent: a chunked body is kept joined, the headers the library adds to a request are not listed, and of a request redirected within its origin only the last answer is seen; a redirect to another origin is kept as the 3xx answer it is. A request that gets no answer leaves no record, and card pictures are not kept.

### Added
- Stop fetching a source by naming it in the config. `skip = ["manapool", "mtgo"]` takes the names `riffle watch` takes, and `mtgo` for the trickle. A sync, `riffle watch <store>`, and `riffle mtgo trickle` ask a skipped source nothing and say so in the log: `Mana Pool prices: skipped, nothing asked: manapool is on the skip list in ~/.config/riffle/config.toml`. A name on the list that is no source is a `setting` warning, since the source it was meant for is still fetched. `riffle watch` and `riffle mtgo trickle` now warn of each setting that can't be read, as the sync does. With `scryfall` skipped, a sync still loads the catalog and snapshots prices from the files already kept. `riffle status` and `riffle check` still judge a skipped source by its own clock, so in time they call it late.

### Added
- Tell the owner when a scheduled job fails. `notify = ["<command>", "<word>"]` in the config names a command. A run whose output is not a terminal and that exits with a failure runs it with one more word, such as `riffle watch manapool exited 1: Mana Pool singles failed`. The notice is sent once for each run of failures: a job that keeps failing says nothing more until it has run clean. The run itself sends it, so launchd's jobs and systemd's are told of alike, and the installed jobs don't change. A notice that can't be sent is a `failure notice` warning in the job's log, and the next failed run tries again; the command gets 60 seconds. A run killed outright sends nothing.

### Fixed
- The cutover test reads the status on a fixed day; it read the real clock, so it failed once 14 days had passed since its shadow's day.
- The layout test counts only the files git tracks, so a file a person's global ignore file hides, which the tests cannot see from their own home, no longer fails it.
- A backup's snapshot carries the job's clock (`restic backup --time`), so a drill picks the snapshot from before the time it names by the time the job ran.
- The tests pass from the pre-push hook: git's hook variables (`GIT_DIR` and the rest) no longer aim the tests' own repositories at the checkout's.
- fsck reports a record whose gzip member does not unpack as damaged; warcio had read such bytes as an uncompressed record, so now and then it reported the record lost.
- The suite runs on Python 3.12 and 3.13: two annotations named things only 3.14 resolves late, and the fixture store's gzipped body is fixed bytes rather than whatever this Python's gzip writes. Ruff's TC004 now catches the first kind.
- The Android app compiles against API 37.2, which the Compose libraries now need.
- CI hands `node --test` the test files, not their folder.
- Empty-answer counts are no longer lost when two jobs record at once. Every store's watch and the sync shared one `empty-answers.json`, each under a lock of its own, so the second to write could drop the first's count. Each collector store now keeps its own `empty-answers.json`, versioned, written only under the store's lock, and starts from its entries in the shared file, which is left as it is; a list that has answered empty for a day is a warning.
- The core's Kotlin binding compiles and passes every contract test the other bindings run, and `Value.Map` is `Value.TextMap` in Kotlin.
- A format with no pool of its own sends the core none, so a check no longer finds every card outside it.
- The earlier commands (`status`, `check`, `sync`, `init`, the run lock, and `db backup`) use `$RIFFLE_DATA` as the platform's jobs do, so both read one data directory.
- The earlier collectors follow a redirect only within its origin (the same host and port, or http to https on the same host, never back), at most five hops, and hand any other back unfollowed: a 3xx from `net.get_once`, and "HTTP 302 to X, not followed" from the other fetches. `riffle.net.counting()` lists every request sent, each try, each hop, and each failed connection included.
- Every fetch failure of the earlier collectors says what kind it is (`FetchError.kind` and `.status`), named as the platform's sources name outcomes; a certificate that fails its check is `net.Untrusted` and is not tried again. `net.get_once` returns an error's body and every answer's headers, and `Fetched` carries the answer's headers.
- A damaged collector state file (the MTGO trickle's pace, owed list, months, ages, and misses, tcgcsv's `requests.json`, Cardmarket's `games.json`, and a store's `empty-answers.json`) no longer stops its collector or is lost: it is set aside beside itself as `<name>.damaged-<YYYYMMDDTHHMMSSZ>`, with `-1`, `-2` added rather than overwriting, an error naming it is logged, and that state starts fresh. The trickle's pace and owed list carry a version (`{"version": 1, "data": …}`), a file of another version counts as damaged, and a file saved before is read as version 1.
- The MTGO trickle obeys mtgo.com's robots.txt, keeps each event page as served, logs every request, redirects included, and no longer stops at a page that answers an unexpected status.
- tcgcsv's collector stops asking when it is throttled, counts every request, retries included, over 14 days, keeps multi-line files as served, keeps both categories whose names make one slug, and learns how often to ask for products again.
- A list answering under a new ETag is compared with the kept copy before the ETag is taken. Card Kingdom stamps in the repeated autumn hour are flagged, and a list stamped after its fetch is set aside and not kept. Scryfall's links and set-list pages are followed only to its own https hosts, up to 20 pages, and no file time is used as a Scryfall publish time. MTGJSON's unpack limit is learned from each file's kept size, and GoatBots logs no `entry_time`.
- The mana-base analysis counts a land that searches for lands, such as Polluted Delta or Evolving Wilds, as a source of every colour the list's lands it can find make, as Karsten's 2022 article counts a fetch; a land that makes its commander's colour identity, such as Command Tower, makes that identity in a Commander list and nothing in another; and a 60-card list's Karsten sources are interpolated between his 20-, 25-, and 30-land columns by its land count, clamped to them and rounded up, as the article suggests.
- The mana-base analysis no longer counts a land whose mana depends on other lands as a source of all five colours. A land that makes what an opponent's lands could, such as Exotic Orchard, makes the commanders' identity in a Commander list, where Karsten's 2022 article counts it as three-fourths of a source of any colour, and no colour in another list; a land that makes what another of your lands could, such as Reflecting Pool or Gond Gate, makes no colour, since it only copies one another land makes. The report's Decisions table says why, and names the lands still counted as the catalog says: those whose mana pays only some spells, such as Cavern of Souls, and those that choose a colour, such as the Thriving lands.
- The mana-base and mulligan analyses play a Commander list as Commander: its first turn draws when scoring a mana base, and Karsten's keep rule sends back a free seven of two lands, as his 2022 article says. Both cite that article by its address, record the metagame build when they read the public lists, and are tested on real-shaped 60-card and Commander lists; the golden catalog holds Island, Mountain, Volcanic Island, Counterspell, Brainstorm, Ponder, and Preordain so a run over its lists has a mana base to score.

### Fixed
- Bound every fetch in time and in size. `timeout` bounded only each wait for more bytes, so an answer that trickled in never timed out, and nothing bounded how large an answer could be. Once an answer starts, its body now has `timeout` plus a second for every 16 KiB received, and may be at most 256 MiB when read into memory or 16 GiB when streamed to a file, counted as received and, for a list that is unpacked, as unpacked. An answer past a bound is a failed fetch that leaves no file behind, and one whose `Content-Length` is over the bound is refused before its body is read. An answer read into memory that ends short of its `Content-Length` is a failed fetch too, as a download's already was. A gzip list is unpacked a step at a time and never past its limit; every member of it is written, anything after the last member is refused, and `Fetched.unpacked` says when the bytes written are not the bytes served.

### Fixed
- Read `Retry-After` as an HTTP date as well as a number of seconds. A source that answered 429 or 503 and named a time to come back was asked again after the short default wait, sooner than it asked. The wait is now what either form asks. One longer than five minutes isn't slept through, where a wait in seconds was before, however long: the fetch fails, naming the time the source gave, and that time is kept in `not-before/<host>` in the data folder. Until it's past, no fetch asks that host anything, in the same run or a later one; each fails with `not asked: <host> asked to wait until <time>`. A throttle that outlasts the tries (a 429, or any answer with `Retry-After`) also leaves a not-before time, the time the source named or an hour, and the fetch fails with `net.Throttled`. A not-before file that can't be read holds the host back until it is mended or removed, and a time that can't be kept is named in the error. The MTGO trickle keeps its own pauses, as before, and its reader of the header moves to `riffle.net.retry_after`, so there is one.

### Changed
- Reword comments, docstrings, and one help-text example so that none points at something a reader of the repository cannot see. A private patch number is now the date of the change it named (`before 2026-09-29`, `since 2026-09-29`, `since 2026-10-03`, `before 2026-10-05`, `until 2026-10-05`, `since 2026-10-23`); pointers to private notes, audit item codes, a plan and its numbered definitions and propositions, and a review are gone, each replaced by the fact it stood for where the code or the history shows it. The similarity tests state the measures in the names `riffle.analysis.similarity` gives them (`shared`, `only_a`, `a_in_b`), not in set notation such as `|A|`, `s`, `o(A, B)`, and `κ(A, B)`. "The Mac" is "this machine" where the code runs on any machine; comments that name launchd or macOS stay specific. The help of the deck commands (`own`, `price`, `export`, `legal`, `compare`, `similar`) gives `krenko-goblins` as its example slug in place of `aesi-lands`, as the README does. Module paths that the grouping by responsibility left stale are corrected (`riffle.ingest.local.manabox`, `riffle.ingest.local.precons`, `riffle.ingest.remote.scryfall_catalog`, `riffle.ingest.remote._empties`, `riffle.links`, `tests/db/test_postgres.py`), and the launchd backend's `install` and `remove` no longer describe the systemd units: `riffle.ops.schedule.dispatch`, which chooses between the two, does. The comments that grouping dropped are back in their own words: the MTGO trickle's retry and canary rules, the comment on each of its constants, the comment on the `waiting` count of its result and of its status, the comments on `FORMATS` and on a league's 5-0 record, the note on tab completion, the comment on the sync's `NETWORK_WAIT`, the comments on a job's interval, on its label prefix, and on how often a watch job runs, and the opening docstrings of `riffle.ingest.mtgo` and `riffle.ops.schedule`. No statement, value, printed message, test name, or test assertion changes, so two test names keep a private note's wording: `test_definition_2_holds_on_random_zones` and `test_the_failure_bound_is_price_watch_numbers`.

### Removed
- Remove files that do not belong in the code repository. `DESIGN.md`, the design note, is gone: the design is kept outside the code repository, and the README, the package docstring, and the table models' docstring no longer point to the file. `CONTRIBUTING.md` takes from it what a contributor needs: where to start reading the code, the three import rules that `tests/repo/test_layout.py` keeps and two that no test checks, and where a test goes under `tests/`. `MIGRATION.md`, the table of where the original scripts went, is gone too: it named module paths that have since moved and a color table that has since been removed, and the scripts stay at tag `v0.1.0`. `.gitignore` loses the lines for DuckDB and Parquet files, the `data/` and `.obsidian/` folders, and `*.egg-info/`, which no Riffle command or build writes; `out/`, where `riffle export --out` may be pointed, stays. The logo's generator and the drawings no page links move from `docs/art/` to `scripts/art/`. In the README, the example decks are now `krenko-goblins` and `amulet-titan`, and the notes on running the tests and on the git hooks move to `CONTRIBUTING.md`, which the README points to. Command names and behavior stay the same.

### Removed
- Remove unused Python code: `riffle.analysis.legality.playset_eligible` and its `BUILT_FORMATS` tuple (a rule for when to buy four copies of a card, which only its own test called), `riffle.analysis.pricing.DeckPrice.unpriced`, `riffle.models.card.Printing.is_old_border`, `riffle.models.deck.BOARDS`, `riffle.ingest.local.decklist.load`, `riffle.ingest.local.manabox.stamp`, `riffle.ingest.remote.pricelists.STORES`, and `riffle.ops.schedule.jobs.Status.program`, with the `program` key that `riffle.ops.schedule.launchd.parse_print` read to fill it. Remove the re-exports of the `riffle.ingest.mtgo` package, where each name stays in `riffle.ingest.mtgo.pages`, `riffle.ingest.mtgo.storage`, `riffle.ingest.mtgo.trickle`, or `riffle.models.metagame`, and the re-exports `riffle.ops.schedule.WATCH_EVERY` and `riffle.ops.schedule.Runner`, which stay in `riffle.ops.schedule.jobs`. Remove four parameters no caller passed: `dest` of `riffle.ingest.remote.scryfall.fetch_sets`, `bulk` of `riffle.ingest.remote.scryfall.snapshot_prices`, and `read` of `riffle.ops.status.job_logs` and `riffle.ops.status.jobs_lines`. None had a caller in the application or the checked external scripts. The test of `playset_eligible` goes with it; the test that `load` reads a list saved on Windows now reads the same file through `riffle.vault.from_file`. Command names and behavior stay the same.

### Fixed
- The card catalog loads again when a source gives one set's code to another in the same update. Scryfall's set list of 2026-11-17 renamed Black Lotus Unknown Planechase from `punk` to `ounk` and gave `punk` to Prismatic Pride, and every catalog load after it failed with `duplicate key value violates unique constraint "uq_sets_game_id_code"`, leaving the catalog at that day. Set codes are now held one live set per code within a game and checked at commit, as printings' collector numbers are, so codes can move or swap within one load and a retired set gives its code up. Finding printings by set code and number now looks only at live sets. Run `riffle db upgrade` to apply migration 0003.

### Changed
- Share the tests' repeated setup through `conftest.py` fixtures and helpers. Four price-source test files each had their own fake source; the command runner, the launchctl stand-in, a job's log, a kept Card Kingdom list, and the sync's network and step fakes were written again in each file or imported from one test file into another; and about a hundred lines set `HOME` and the XDG folders by hand, though every test already gets its own. Now there is one fake source, one `invoke` runner, one set of scheduler and sync fakes, and fixtures for the data folder, the vault's deck folder, a one-deck vault, a kept price day, a config folder with no config in it yet, and a home with its config and data under `~/.config` and `~/.local/share`. No test module imports from another. No test is added, removed, or renamed, and none changes what it checks.

### Changed
- Clarify sync and collection-pickup docstrings and local names. The docstrings now document file writes, offline fallback, and failure handling. Command behavior stays the same.

### Removed
- Remove unused Python helpers: `riffle.analysis.colors`, whose WUBRG order is now `riffle.common.colours`, with its `archetype_name` and `COLOR_ARCHETYPES` table; `riffle.analysis.legality.target_copies` and `is_legal`; `riffle.net.get_text`, `riffle.ingest.remote.scryfall.is_current`, and `riffle.ingest.remote.tcgcsv.stored_days`. They had no callers in the application or the checked external scripts. Command names and behavior stay the same.

### Changed
- Move full-sync coordination into `ops/sync.py`, with shared source collection and database operations used by the sync, ingest, prices, and database commands. The CLI keeps options, terminal summaries, exit handling, and watch polling. Source order, failure continuation, offline behavior, generated files, and final backups stay the same.

### Changed
- Collect GoatBots' latest prices and card definitions through one shared fetch, publication check, retention, and reporting path. Keep the separate ZIP parsers, extra-day price handling, ETags, stored files, and existing log fields and messages.

### Changed
- Collect Cardmarket price guides and product lists through one shared fetch, validation, and retention path. Each keeps its URLs, JSON fields, ETag keys, stored files, and messages. A missing guide still fails a played game; a product list never served is still noted without failing.

### Changed
- Share JSON-object reading across the pace, precon, empty-answer, and MTGO month caches, and share temporary-file replacement across ten writers. Each caller keeps its file format, partial-file cleanup, and durability policy; unchanged notes still stay untouched. Strict readers still report corrupted state.

### Changed
- Group the code by responsibility: CLI command modules, local and remote ingestion, MTGO page parsing and storage, shared watch logic, and operations. Metagame records live independently of the MTGO collector, shared link handling no longer belongs to output, and scheduler backends use shared job definitions without importing the dispatcher. Tests follow the same layout. Commands, configuration, stored files, database revisions, and job labels stay the same.

### Added
- `riffle db backup` dumps the database to `~/.local/share/riffle/db-backups/tcg-<UTC time>.dump` (`pg_dump`'s custom format, compressed with zstd), reads the dump back whole before giving it its name, keeps its SHA-256 beside it (`tcg-<UTC time>.dump.sha256`), and removes the database's dumps older than a week, keeping the newest whatever its age; when older ones can't be removed, the backup is a warning that says why. `riffle sync` does the same as its last step, `database backup`, unless `--offline`. `riffle db restore <dump>` refuses a dump that no longer matches the SHA-256 beside it, then replaces everything in the database with the dump in one transaction: afterwards the database holds exactly what the dump held, without a table the dump lacks, or, when anything fails, what it held before (`not restored: …; the database is as it was`); Ctrl-C ends the load on the server too, so it rolls back. It asks first at a terminal and needs `--yes` anywhere else, and says when the dump's schema is behind (`run: riffle db upgrade`). Both run `pg_dump`, `pg_restore` and `psql` inside the database's container, so no machine needs a Postgres client, and both refuse when `database_url` names a Postgres other than the one this machine runs in Docker; in a sync that is a warning, and any other failure fails the step. Each program in the container has a time limit, a minute to say which server it runs and half an hour for a dump, a read-back or a load, so a Docker that stops answering fails the step instead of holding up every sync after it. `riffle status` gains a `db backup` line: when the newest dump was made, its size, and how many there are. On a Mac, Riffle finds `docker` in `/usr/local/bin` or `/opt/homebrew/bin` when PATH lacks it, as a launchd job's does, so `riffle db up` works from one too. Before, the database had no backup, and moving it meant running `pg_dump` by hand inside its container.

### Changed
- `compose.yaml` takes Postgres's address and the place of its files from `.env`: `RIFFLE_DB_ADDRESS`, the address it publishes port 5432 on, `127.0.0.1` unless set, and `RIFFLE_DB_DATA`, its files, the Compose volume `pgdata` (`tcg_pgdata` to Docker) unless set, or a folder on the host when it's an absolute path (`./` and `~/` work too; Compose makes the folder when it isn't there). A server can publish on its Tailscale address and keep the database on its own disk, while a machine with neither set gets the same container on `127.0.0.1` with the same volume. With an address set, Postgres answers only there, so the server's own `database_url` and `~/.pgpass` name it too. A database already in the volume stays there when `RIFFLE_DB_DATA` names a folder, which starts empty. Before, both were fixed in the file.

### Added
- `riffle schedule` writes systemd user timers on Linux, so a server runs the jobs as the Mac does: each job is a service and a timer in `~/.config/systemd/user/`, named by its label (`gg.riffletcg.riffle-sync.service` and `.timer`, the trickle's and each watch's the same way). The sync's timer fires at each time in the machine's own zone and, with `Persistent=true`, makes up a run missed while the machine was off; the trickle's and the watches' fire every 10 and 5 minutes from their last start, all to the second (`AccuracySec=1s`), and none starts a job still running. New times rewrite and restart the timer only, so a sync that's running isn't killed, and removing a job disables its timer and lets a running job finish. `riffle schedule show`, `status` and `check` read the timers through `systemctl --user show`. `schedule set`, `trickle` and `watch` print `systemd timer <unit> enabled`, and, when lingering is off, `jobs stop when you log out; to keep them: sudo loginctl enable-linger <user>`, installing all the same. Without `systemctl`, `riffle schedule` says `scheduling needs systemd on Linux`, and anywhere but macOS and Linux `scheduling runs on macOS (launchd) and Linux (systemd)`; both exit 2 and write nothing. A trickle's or watch's first run comes as soon as its timer is installed, and a sync time that passed since the sync last ran, while the machine was off or when `set` adds it, is made up at once. Removing a job also clears the time of its last run that systemd keeps for the sync, so setting it again later doesn't start one at once. `schedule show` gives no last exit while a job is running, since systemd clears it at each start, and says `loaded unknown (…)` when there's no user manager to ask. Before, on Linux `riffle schedule` wrote a plist and crashed (Fixed, below).

### Changed
- No default vault. A new config has `vault = ""`; `riffle init` asks for the vault on a terminal, or takes `--vault <folder>` and refuses an empty one (`no folder given`) or a folder that isn't there (`no folder at …`); in a config that exists it changes only its own vault line, the one before any table, quoted or not, and it leaves a config alone that wouldn't read back with the new vault, saying to set it by hand. Until a vault is set, `decks`, `own`, `legal`, `price`, `compare`, `similar`, `export`, `prices log`, `card`, `check vault`, `check collection` and `sync --watch` stop before they open the database, saying `no vault set: set vault = "~/your-vault" in ~/.config/riffle/config.toml, or run riffle init`, and exit 2. A deck given by the path to its `.md` or `.txt` file needs no vault, but for `similar`, which compares it with the vault's decks. `riffle sync` still keeps the day's prices and picks up a ManaBox export, and fails only its vault step, with that line; a vault that exists without its notes folder yet gets a warning saying where the decks go, and nothing is written into it. Before, the vault defaulted to the author's own folder, which `init` wrote into every new config, and a stranger's every command then stopped at a notes folder that wasn't there, naming that path.
- The launchd jobs are labelled under the project's domain: `gg.riffletcg.riffle-sync`, `gg.riffletcg.riffle-mtgo` and `gg.riffletcg.riffle-watch-<store>`, where before the labels carried the author's name. Jobs installed under an old label keep running, but `riffle schedule` doesn't see them: unload each (`launchctl bootout gui/$(id -u)/<label>`), delete its plist from `~/Library/LaunchAgents`, and install the jobs again with `riffle schedule set`, `trickle` and `watch`.
- Every test runs under its own `HOME`, with a vault at `~/vault`, so none reads the real `~/Downloads`, `~/Library/LaunchAgents` or vault; libpq still finds the password in the real `~/.pgpass`, through `PGPASSFILE` unless that's set already. A test fails when a file under `src/` names the author's folders or account, or a shell block in the README uses a zsh builtin.

### Fixed
- `riffle schedule` on Linux wrote a plist and then ended in a `FileNotFoundError` traceback. It writes systemd timers there now (Added, above); where there's neither launchd nor systemd, every `schedule` command says so before it writes anything, exit 2, and `riffle status` says `no scheduler on this platform yet` for its jobs.
- The README's Install stopped at `riffle init`, before the database, whose password step came later and ran only in zsh (`print -r`, which bash doesn't have). Install is now the whole path in any POSIX shell, on a Mac or on Linux: the password into `.env` and `~/.pgpass`, `riffle db up && riffle db upgrade`, `riffle init --vault`, then `riffle sync`. Tab completion makes `~/.local/bin`, says how to put it on PATH, and installs for zsh, bash or fish; and `riffle db up` without Docker names Docker Engine for Linux, and OrbStack or Docker Desktop for macOS. CONTRIBUTING's setup carries the password step and says the database tests skip without Postgres.

### Changed
- A deck whose note sits in `mtg/.data/` gets its data note in `mtg/.data/_generated/` and its version log in `mtg/.data/_log/`, out of Obsidian's view: Obsidian indexes no folder whose name starts with a dot. `hidden_folder` in the config names the folder, `.data` unless it says otherwise; a name without a leading dot is named at the next sync, and `.data` is used. A deck moved in or out keeps its log: the sync moves it beside the list, its history whole, and says so. A card linked only from notes Obsidian can't see gets no card note. Before, every deck's data note and log were written in view wherever its list sat, so moving the vault's 11,757 pool decks behind a dot would have left most of their weight in Obsidian's index, and every sync would have written it back. A log in both folders is named for a person to merge, and so are two deck notes with one name, whose logs stay where they are. The sync's lines of moved logs and removed notes show ten names and how many more, where the first sync after a move would have named thousands.

### Fixed
- An export put back by hand with `riffle ingest manabox <file>` stays the collection. The collection kept the export's own modification time, so the next sync took any export in `~/Downloads` made after that time for a newer one and undid the restore. A collection put in by hand now takes the time it was ingested; one a sync picks up still takes its export's.
- `riffle status` and `riffle check` say when data was lost or a job failed, where before they said "all right". The sync failed ten runs in a row from 2026-10-13 to 2026-10-17 while Postgres was down, and the Mac slept on battery from 2026-10-15 to 2026-10-19, so the Card Kingdom watch ran 30 times of 288 on 2026-10-17 and kept 19 of its 24 singles lists that day; nothing but the logs showed either. Now each run in a job's log ends with a closing line, `22:14:12  exited 1 after 12m 07s`, and `riffle status` names the sync's last run when it failed, and how many failed in a row, until a run passes; it also counts the steps that failed in the last 24 hours, naming the last, and names each day a job run every few minutes started fewer than nine tenths of its runs. `riffle check` names each day a source kept nothing between days it did (Cardmarket's 2026-09-26), and each day Card Kingdom or Mana Pool kept fewer than nine tenths of the lists its usual gap makes a day, without failing over them, since they can't be fetched again, and like `riffle status` the days in the last two weeks a job ran too rarely; it exits 1 over a job log it can't read. `riffle schedule show` gives each job's last run and how it ended, when a job run every few minutes runs next, the run it's failing on, and its steps failed in the last 24 hours, where before it gave only launchd's last exit, which starts again at each reload. The store's line in `riffle status` gives the days of disk left at this week's rate, and the sync warns under 14 days as well as under 50 GB. With `backup_log` in the config naming a backup job's log, `riffle status` says when the last backup and check went well, or since when it has failed, where before it asked only Time Machine and called the store unprotected. MTGO's strip counts only events stored with their decks, and an event kept both in the store's top folder and under its month is counted once, its top copy set aside as `<slug>.json.dup`.

### Added
- Every ManaBox export Riffle sees is kept in `~/.local/share/riffle/manabox/` as the file it was, named by when ManaBox made it (`2026-10-18T084152Z.csv`), with its SHA-256 in a `.sha256` file beside it: the collection, and each export in `~/Downloads`. Before, each export replaced the one before it, and what changed in the collection between them was lost. A sync that picks up an export says why it took it and what changed: `picked up ManaBox_Collection 8.csv from Downloads (newer than the collection), kept as manabox/…; since the export of 2026-10-18 08:41 UTC: +12 copies, −3, 2 moved binders`. It warns when more than half the copies would go, or when the columns it compares changed. `riffle ingest manabox <kept file>` puts an export back, `--diff` lists every copy that changed, and `riffle check collection` counts the exports kept. The binder, condition, language and purchase price columns are read.
- The MTGJSON watch reads each new build's `BuildManifest.json`, MTGJSON's list of every file it serves, and sorts it: the 16 files Riffle keeps, the rest left out by rule (the same files in other forms, each set's, format's and deck's own file, the CSV and Parquet copies, and `ReferralMap`, listed but never served), and anything new. A new file is held in `mtgjson/aside/`, named by its Last-Modified and checked against its `.sha256` when MTGJSON serves one, and the step warns every build until it's given a rule. A kept file the manifest stops listing is a warning too. Before, a file MTGJSON added after 2026-09-29 was never kept and nothing said so, and when the build of 2026-10-18 04:45 UTC listed no price files, nothing showed it. A build that sorts cleanly ends its line `20,329 files, 16 kept, the rest left out by rule`.
- `riffle compare <deck> <deck>`: how alike two decks are, the main deck and the sideboard each on its own, basic lands aside: the cards they share, the swaps between them (the cards to change to turn one into the other), Jaccard, how much of each is in the other, and, for Commander and Duel Commander lists, whether one is a variant of the other (20 swaps or fewer under the same commander, the line measured on players' own lists, or 10 under another commander, the vault's line of 2026-10-05). `riffle similar <deck>`: the nearest decks to one in its format and, for Commander, its colors, by the main deck's swaps, with the sideboard's beside them. The whole 75 is never measured as one, since cards moved between the main deck and the sideboard cancel in it.

### Changed
- A watched list whose schedule is learned is asked at least every hour, and at least four times in its shortest gap unless that would be more often than every 5 minutes. Before, the far interval was half a daily list's shortest gap (12 hours) in the week after it learned, and 5 to 6 hours after that, so a list published off schedule and replaced within that time was lost: Cardmarket's second guide of 2026-09-30 lived 7.1 hours. A learned list's `next asked` line now names a time at most an hour after its last check, sooner when its window opens first or its gaps are short.
- Renovate takes over dependency updates from Dependabot's version updates, with its settings in `renovate.json`: weekly updates grouped by ecosystem (Python, Rust, the toolchain, each pnpm project, Gradle, Swift, the workflows' actions, container images, and pre-commit hooks), each version only once it has been public for seven days, security updates at once, lock file maintenance, and container images pinned by digest. GitHub's Dependabot alerts stay on.

### Added
- `SECURITY.md`: how to report a vulnerability privately, through its reporting link, what counts, which versions get fixes, and a 90-day disclosure limit. It covers the service, sync, releases, the apps, and the companion.

### Changed
- The test suite's six `type: ignore` and `noqa` shortcuts are gone: the fake MTGJSON and GoatBots sources type their `modified` stamp with a sentinel class, fakes and the deliberately unusable connection pass through `typing.cast`, and a lambda assigned to a name became a function.

### Added
- A guide for reporting problems and contributing, `CONTRIBUTING.md`, and four forms for GitHub
  issues: a bug, which asks where it happened; wrong data, corrected field by field; a source change;
  and an idea. Anyone can open an issue; a security problem is reported privately through GitHub
  instead. Pull requests are by invitation only, with a pull request template and `CODEOWNERS`.
- A logo, favicon and banner. The mark is nested arches in purple and orange whose halves take turns
  crossing at the top, the way two packets of cards interleave in a riffle shuffle; the colors stay
  distinct for red-green and blue-yellow color blindness, and the shapes show the interleaving without
  them. The browser tab shows the favicon (`favicon.svg`, with `favicon.ico` for older browsers and
  `apple-touch-icon.png` for a phone's home screen); a shared link shows a 1200 by 630 card (`og.png`).
  The README opens with the banner. Every file is drawn by `scripts/art/draw.py`, with the lettering as
  outlines from Inter (SIL Open Font License) so it looks the same on every computer. The website
  serves the icons and the link preview from `web/static/`, where the script writes them.
- Misread printings corrected by their art. ManaBox's scanner matches a card by its art and often records a
  precon's card under an earlier printing of the reprint (most of the Foundations Commander boxes' cards went
  under TDC, SOC, M3C and others rather than FDC). A box you own is registered by its deck note's
  `source: precon:<box>`, named as MTGJSON names it or without its parenthesised part (`Counter Blitz` for
  `Counter Blitz (FINAL FANTASY X)`), or with its set where MTGJSON has two of one name. A card a registered
  box holds, recorded under another printing with the same illustration (Scryfall's, the front face's on a
  two-faced card), is read as the box's printing, never more copies than the boxes hold; basic lands and
  copies with other art stay as recorded, and the export itself is never changed. Each box's list comes from
  MTGJSON's deck files in the store, kept in `precons.json` in the data folder and read again only when a box
  is registered or a newer build is kept. Card notes and the pinned imports then show the box's printing,
  and the collection summary values the copy at its price. The sync says `precon boxes: 13 registered; 482
  copies read as a box's printing; 14 copies the boxes hold not recorded as theirs (riffle check
  collection)`, and names a box it can't find or that names two decks.
- `riffle check collection`: each copy read as its box's printing (`Arasta of the Endless Web: TDC 244 → FDC
  188, 1 (Tramplesaurus Rex)`), and each copy a box holds that the collection doesn't record as the box's
  printing, with where the card is recorded instead; exits 1 only for a box it can't read, since a card may
  have left its box.
- Card notes: every card a note links gets a note of its own, so hovering a card in any list shows it (with
  Page Preview on). `riffle sync` writes them into `mtg/_generated/cards/`, one for each card linked anywhere
  under the notes folder or in Riffle's own tables, named so the link opens it. A note holds the card's
  picture (both faces of a double-faced card), links to its Scryfall, EDHREC and Gatherer pages, each face's
  cost, type, stats and text, its price with the Scryfall day (kept while the price moves less than a cent),
  its legality in the formats the vault has lists in, and the copies owned by printing; the lists running it
  are its backlinks. The picture is the card's newest plain printing, English, sold without foil: never a
  foil, and a card printed only in foil has none. Each note is written only when it changes, and a card no
  note links any more loses its note. A link whose target is a note's name opens that note and gets no card
  note. The sync says `card notes: 10,122 (12 written, 3 removed)`, warns when a link can't open its card's
  note as written or a card has no note because another note or card has its name, and when pictures
  couldn't be fetched. Two settings: `card_notes = false` removes the folder at the next
  sync (`card notes: off (10,122 removed)`); `card_images = "cache"` (the default) keeps each picture in the
  vault, about 100 KB a card, fetched once by an online sync and linked from Scryfall until then, `"link"`
  shows Scryfall's, `"off"` none. A value that can't be read is named at the sync, and the default used.
- `riffle check vault`: each card link that can't open the card's note as written, with the link that
  would (`[[Fire // Ice]] in 3 notes: write [[Fire|Fire // Ice]]`), and each linked card with no note, since
  another note or card has its name; exits 1 if any. Riffle's own notes aren't checked: its tables are
  rewritten each sync, and the version logs keep the full names they were written with.
- `riffle card NAME`: what the card's note holds, in the terminal: each face, the price, legality in the
  formats your lists are in, the copies owned, and its Scryfall page; `--open` opens the page. A name no card
  has says `no card named '…'` and exits 1.
- `riffle prices log [CARD…]`: each card's price on every Scryfall day the store keeps, a line a card a
  day as `date | card | paper | tix`, by the rule deck prices use (the cheapest printing that can be played;
  MTGO, the cheapest tix). With no names, every card on an unticked `#mtg/buy` line, as the vault's
  `_log/prices.md` had them. A name that isn't a card says `no card named '…'` and exits 1; a kept day that
  can't be read is named, left out, and exits 1; with no days kept it says `riffle sync` keeps one a day.
- `riffle decks` shows each deck's format, strategy, colors (`GU`, `C` for colorless), cards, and when its
  list was last checked, sorted by name or by `--sort format|strategy|colors|cards|checked|to-buy`, and
  narrows to `--format`, `--strategy`, `--archetype`, `--colors` (exactly these, in any order) and
  `--to-buy N` (at most N cards still to buy, read from the collection, in a column of its own). A value no
  deck has is refused with the ones there are (`no deck has format moden; the vault has commander, …`), or the
  close ones among many; filters that together match nothing say `no decks match` and exit 1.
- `riffle status`: what Riffle has kept, at a glance. Each source's last 14 days (`--days N`) as a strip, one
  cell a day by the source's own clock, read from what `riffle check` reads: Card Kingdom, Mana Pool,
  Cardmarket, MTGJSON, GoatBots, tcgcsv's prices and products (each game's day), Scryfall, and MTGO's events
  by their dates. A cell's height is what was kept that day against the busiest day its row shows, in the
  progress bars' braille (`⣀ ⣤ ⣶ ⣿`); `✗` is a day with nothing kept between days that had some, `·` one not
  kept yet, and a row ends with its count and riffle check's verdict (`1 wrong`, `late`). Shape carries the
  meaning and color only repeats it, in the progress bars' purple, so it reads in a log and for every kind of
  color vision. Under the strips: MTGO's owed events by month and how far back its indexes are read, each
  scheduled job loaded and any whose last run didn't exit 0, the store's size and the disk's free space, and
  whether Time Machine has a destination. It asks no source anything; a source whose files can't be read
  shows `unreadable (…)` on its row and the command exits 1.
- Each set's products from tcgcsv, kept in `tcgcsv/products/<game>/` by the run rule: the catalog that names a
  price's `productId` (name, number, and `extendedData`: rules text, rarity, and for most games color, cost and
  type), for every game tcgcsv carries. Only the prices were kept, so a One Piece, Lorcana, Star Wars: Unlimited
  or Pokémon price couldn't be named, and a product TCGplayer drops before it's kept can't be named later. After
  the day's prices, a set's products are asked when the set is new, when its `modifiedOn` on the day's set list
  changed, or when they weren't asked since the day before's publish: every set at least every two days, new
  sets first, then changed ones, then the longest unasked, across every game. Each game's day is one list, a
  line a set with its fetch time, `Last-Modified`, `modifiedOn` and the file as served, the sets not asked that
  day as they were last asked; it's kept once none of its sets is due, or as it stood at the next day's run.
  The step says what it asked and why: `tcgcsv products: 2,361 sets asked (12 new, 9 with a new modifiedOn,
  2,340 not asked for two days, 0 of those changed); 91 games kept`, and each run's counts go in
  `tcgcsv/watch.jsonl`. Sets past what the day's requests leave are owed (`945 owed: today's requests are spent,
  so the next day's run asks them`, a warning); a set that fails is named (`fab set 200 failed (not the expected
  JSON; set aside as …), asked again at the next day's run`), and no answer ends the step. `riffle check` checks
  each day's list against its record.
- `riffle watch scryfall`: Scryfall's bulk files under a watch job of their own (`riffle schedule watch` installs
  it with the other six), so a publish is kept within minutes, not at the next sync. Each file is up only until
  the next replaces it, about 12 hours, and only the sync asked for them: a sync that didn't run, or failed at
  Scryfall, lost that publish. Each bulk type is a list asked when `riffle.cadence` says its next is due, learned
  from its own publish times (every firing until it has 14 gaps); the types are the ones kept so far, and one
  the index lists beyond them is kept the run it's first seen. A run asks the bulk index once, for every type
  due; each check goes in `scryfall/watch.jsonl`, and the files are kept as before. The sync's Scryfall step
  runs the same watch for every type, under the store's lock: one that finds the watch asking says `another
  run is asking for its lists` and carries on with the files kept. An index that fails fails the first type
  with its error (`Scryfall's bulk index: HTTP 503`) and each type after it (`not asked: Scryfall's bulk index
  failed`); a type the index no longer lists warns instead of failing; an unexpected error's traceback goes to
  `errors.log`, as in every watch. `riffle check` judges each type's lateness from its publishes.
- Every publish of each source's catalog is kept, by the run rule, each file a list of its own asked when its own
  next is due (`riffle.cadence`) with the ETag of the last one kept. MTGJSON: every file of each build, in
  `mtgjson/lists/<list>/` under its `Last-Modified` (AllPrintings, AllIdentifiers, TcgplayerSkus, AtomicCards,
  AllDeckFiles, cardIdentifiers.csv, CardmarketIdentifiers, SetList, DeckList, Keywords, CardTypes, EnumValues,
  CompiledList, Meta and BuildManifest), unpacked whole and checked against its `.sha256`; the per-set and
  per-format files hold nothing AllPrintings and AtomicCards lack (checked 2026-09-30) and aren't kept.
  Cardmarket: every game's singles and non-singles product lists, in `cardmarket/products/<game>/<kind>/` under
  their `createdAt`; one Cardmarket has never served (accessories') is asked for again once a Cardmarket day, at
  the look, so it's kept from the first day it answers. GoatBots: the card definitions, in `goatbots/lists/cards/`
  under the zip's `Last-Modified`. `riffle check` hashes the new lists and notes their lateness (Cardmarket's line counts lists: its guides and product lists). Lists not due
  share one line naming the next (`MTGJSON 16 lists: none due; prices today next asked …`).
- A list fetched whole under a time already kept (its ETag lost or changed) is compared with the one kept, for
  MTGJSON's files and GoatBots' prices and definitions: `have …; the same as the one kept`, or, when it isn't,
  the copy is set aside in `<store>/aside/` with a warning, since it may be the only one of what the source
  served.
- Cardmarket games are learned, not only listed: once a Cardmarket day (the first run after a guide made since
  the last look), `riffle watch cardmarket` and the sync ask for the guide of every game ID not known, from 1 to
  five past the highest known, by its first bytes (`Cardmarket new games: no new game; asked 4, 14, 25-29`).
  Each ID whose guide answers is a game, named from the first `categoryName` in its singles product list
  (`Cyberpunk Single` is `cyberpunk`, `game-<id>` with a warning if the list gives none), kept in
  `cardmarket/games.json`, and asked for from then on like the rest, its first guide in the same run. A look
  Cardmarket doesn't answer saves nothing and warns, and the next run looks again; a `games.json` that can't be
  read is set aside in `cardmarket/aside/` and its games learned again. Each look is logged in
  `cardmarket/watch.jsonl`, and `riffle check` judges the learned games' lateness too.
- MTGJSON and GoatBots are watched too: `riffle watch mtgjson` and `riffle watch goatbots`, each a job of its own
  under `riffle schedule watch` (six watch jobs), asked when its next list is due, with the ETag of the last file
  kept. MTGJSON's `AllPricesToday.json.xz` is checked against its `.sha256`, unpacked whole, and kept in runs
  (`mtgjson/lists/prices-today/`) under its `Last-Modified` (`kept the list built 2026-09-30 06:13 UTC
  (2026-09-30), 53.3 MB: a difference of 2.3 MB`); one that doesn't match its `.sha256` fails and is asked for
  again whole. GoatBots' price file is kept in runs (`goatbots/lists/prices/`) as its own bytes, under the zip's
  `Last-Modified` (`kept 2026-09-29's list, made 2026-09-30 03:15 UTC, 76,070 prices: a difference of 8 KB`); a
  zip holding more than one price file keeps the newest and is set aside whole. A file with no `Last-Modified`, or
  a zip with no price file, is set aside in `<store>/aside/` and its step fails. Each check is logged in
  `<store>/watch.jsonl`, with the served file's SHA-256, size and ETag, and `riffle check` hashes both stores'
  lists and notes their lateness.
- tcgcsv and Cardmarket are watched too: `riffle watch tcgcsv` and `riffle watch cardmarket`, each a job of its
  own under `riffle schedule watch`, so a day that fails to fetch is asked for again at the next run, not the next
  sync. Each is asked only when its next list is due, learned from its own lists and checks (`riffle.cadence`):
  from its expected time (the last list plus the median of its last 14 gaps), less a lead that leaves at most one
  list a year before it, until the list comes; otherwise every far interval, the longest that keeps the lists lost
  to failed checks under one a decade on its own checks' failure rate over the last week. tcgcsv's settles near 6
  hours, about 5 requests a day against 288. A run not due says when it asks next (`next asked 14:05 MDT; its next
  day expected 14:05 MDT`); a Cardmarket guide not new costs a 304 with the ETag of the last one kept.
- Each tcgcsv game's finished day and each Cardmarket guide is kept in runs (`tcgcsv/lists/<game>/`,
  `cardmarket/lists/<game>/`), as Card Kingdom's and Mana Pool's lists are, and `riffle check` hashes them and
  notes each one's lateness. A tcgcsv day's `kept.json` says where its game is kept; the days before stay as they
  were, `prices.jsonl.gz` and `daily/<day>/<game>.json.gz`.
- Every list Card Kingdom and Mana Pool publish is kept, not one a day: Card Kingdom makes a new list every few
  hours and Mana Pool about every half hour. `riffle watch <store>` asks for each of the store's lists once
  and keeps a new one in `<store>/lists/<list>/`, in runs: a run's first list whole, twice, and each later one as a
  zstd difference against it, never against another difference. How long a run lasts is decided by the lists: a new
  list is a difference while that's no bigger than the run's average per list so far, and at most 30 days. Every
  file is read back and its list checked against the list's SHA-256 before it counts; a damaged copy of a base is
  set aside and written again from the other. Each run says what it kept (`kept the list made 2026-09-29 06:36 MDT,
  51.7 MB: a difference of 0.5 MB`), and `<store>/watch.jsonl` logs every check.
- `riffle schedule watch` runs `riffle watch <store>` every 5 minutes, a launchd job per store, so a long
  fetch holds up only its own store; `--remove` takes them out, and `riffle schedule` shows them.
- `riffle check` hashes every list kept since against the log, names a file that changed or went missing and
  whether its base's other copy is whole, and notes how often each list has come lately, and when one is late:
  three of its usual gaps since its last.
- Every bulk file Scryfall publishes is kept, each time it's published (about twice a day), as served:
  `scryfall/bulk/<type>/<published>.jsonl.gz` for default cards, all cards (every language), oracle cards, unique
  artwork, rulings, and Tagger's oracle and art tags, each on a step of its own (`Scryfall rulings: kept the
  2026-09-29 15:00 MDT file, 5.4 MB`). Each download is read whole before it's kept; one that isn't whole gzip is
  set aside as `<name>.bad`, fails its step, and is asked for again next run. A file whose contents, uncompressed,
  are the newest kept file's isn't written again (`the same as the … file; not kept twice`), and
  `scryfall/bulk/checks.jsonl` records every publish, kept or not.
- Scryfall's set list is kept each time it changes, as `scryfall/sets/<fetched>.json`, with every fetch in
  `scryfall/sets/checks.jsonl`.
- An online sync records the disk's free space in `disk.jsonl` and warns on a `disk` step when it's under 50 GB,
  with the days left at the rate it fell over the last week.
- `riffle check` checks every price file Riffle keeps: that it's filed under the day its own stamp says, and that
  it wasn't made after it was fetched (the time in its gzip header, or the file's own). It reads only, prints a line
  per source, names each file that's wrong, and exits 1 if any is. For Card Kingdom and Mana Pool it also says how
  long before its fetch each list was made, which is how Card Kingdom's time zone gets checked.
- Git hooks in `.githooks/`, turned on with `git config core.hooksPath .githooks`: `pre-commit` runs ruff's lint
  and format checks, `pre-push` everything CI runs with the 90% coverage floor, the database tests required.
- `riffle ingest mtgo --max-events N` fetches at most N event pages, newest first; later runs skip what's stored
  and reach further back, so a long backfill spreads over several runs.
- An old MTGO event that comes back empty on three runs, each time right after a good answer, is skipped from then
  on and listed in `~/.local/share/riffle/mtgo-misses.json`; deleting the file retries them.
- Tab completion for deck names and option values. With `riffle` itself on PATH (`uv run riffle` completes uv's
  arguments instead) and `riffle --install-completion zsh` run once, a deck argument completes from the vault's
  deck notes, plus `all` for `legal` and `export`, and `--to`, `--pin`, `--show`, `--board`, `--kind`, and
  `--format` complete from their lists. A path still completes as a file.
- `riffle sync` waits up to two minutes for the network before its first download, since the scheduled job
  runs as the Mac wakes, before Wi-Fi is back. Without a connection by then, it syncs offline: today's
  Scryfall prices from the last download, and the vault from the catalog Postgres already holds.
- The Magic catalog in Postgres. `riffle ingest scryfall` and `riffle sync` load Scryfall's bulk file into
  new tables (migration `0002`): formats, sets, cards, printings, legalities, Magic's own card and printing
  columns, and `external_ids`, the registry mapping Scryfall's, MTGO's, and Arena's IDs to Riffle's. Riffle's
  IDs are derived from Scryfall's (UUIDv5), so every machine gets the same ones. A load writes only rows that
  changed, marks what Scryfall stops listing as retired instead of deleting it, and is skipped when Postgres
  holds the downloaded file already; `--force` loads it anyway. Commands still read the DuckDB catalog, so
  when Postgres is down or its schema is behind, the step says so and the sync carries on.
- Scryfall's set list (parent sets and release dates, which card data lacks) is downloaded after each new bulk
  file, or when missing, into `~/.local/share/riffle/scryfall/sets.json`. A failed download is reported and
  never stops a sync.
- `src/riffle/db/aliases.toml`, for the rare Scryfall ID rename, so a renamed card keeps its Riffle ID.
- License: the GNU Affero General Public License v3.0 or later (`LICENSE`), declared in the package
  metadata too. Card data and images stay under their sources' terms.
- Test coverage: every `uv run pytest` measures line and branch coverage (pytest-cov) and lists the files with
  untested code. CI fails a run below 75%, a floor to raise as coverage grows.
- Mana Pool's price lists, once a day, kept the same way as Card Kingdom's, in
  `~/.local/share/riffle/manapool/daily/<day>/`: `singles` (each printing's market price, nonfoil and foil; its
  cheapest, Near Mint, and Lightly Played or better prices in every finish, etched included; and how many are
  listed), `variants` (the lowest price and how many are listed for each language, condition, and finish), and
  `sealed`. MTGJSON carries only its cheapest price per finish.
- Card Kingdom's whole price list, once a day: for every Magic single it lists, what it sells it for and how many
  it has in each condition (NM, EX, VG, G), foil and etched too, and what it pays and how many it wants; for every
  sealed product, the same without conditions. MTGJSON carries only its Near Mint sell price and its buy price,
  each only while it has copies or wants them, and nothing about the other conditions or quantities.
  `riffle ingest prices` and `riffle sync` keep `/api/v2/pricelist` and `/api/sealed_pricelist` as returned,
  gzipped, in `~/.local/share/riffle/cardkingdom/daily/<day>/`, `<day>` being the Mac's date, since the list's
  `created_at` has no time zone to go by. A list kept today isn't asked for again; each is checked at both ends to
  look like one whole JSON object with a `data` key first.
- Cardmarket's price guides, Europe's prices in euros for every game Cardmarket sells (Magic, Flesh and Blood,
  One Piece, and 17 more) and its accessories: each product's low, average, and trend prices and its 1-, 7-, and
  30-day averages, foils too, sealed products included. `riffle ingest prices` and `riffle sync` keep each game's
  guide once per day Cardmarket makes one, gzipped as returned, in
  `~/.local/share/riffle/cardmarket/daily/<day>/<game>.json.gz`, `<day>` being Cardmarket's own date for it. A
  guide under 20 hours old isn't asked for again. Each game fetched is a step of its own; Magic, Flesh and Blood,
  and One Piece fail when Cardmarket has no guide for them, and the rest are skipped then. If Cardmarket doesn't
  answer at all, the games after it fail at once instead of each waiting out its own retries.
- GoatBots' MTGO prices, from a large MTGO bot chain beside Cardhoarder (whose prices Scryfall and MTGJSON carry):
  `riffle ingest prices` and `riffle sync` keep its average sell price in tix for every MTGO card it trades, once
  per day it publishes, in `~/.local/share/riffle/goatbots/daily/<day>.zip`, and its card definitions (name, set,
  rarity, and foil for each MTGO ID it prices) in `goatbots/card-definitions.zip`, fetched again while they're
  older than the newest day. The first run also keeps its yearly archives of every day, from this year back to the
  first year it has none for (marked `<year>.none`); GoatBots keeps only the last few years, so what it still has
  is kept now. This year's archive is kept as it stands (`<year>-partial.zip`) and again, whole, once the year is
  over. Zips are kept as returned, after checking they hold what they should; one that doesn't says what it held.
- MTGJSON prices for Magic, several stores in one file: Card Kingdom's retail and buylist prices, TCGplayer,
  Mana Pool, Cardmarket (EUR), and Cardhoarder (MTGO tix). `riffle ingest prices` and `riffle sync` keep MTGJSON's
  `AllPricesToday` once per MTGJSON build, in `~/.local/share/riffle/mtgjson/daily/<day>.json.xz`, and on the first
  run its `AllPrices`, the past 90 days, in `mtgjson/90-days/`, so the history starts three months back. A day
  missed later (the Mac was off) comes back with a new 90-day file, kept when a day is missing, at most every 30
  days. Files are kept as returned, named by the date inside, once each matches MTGJSON's `.sha256` of it and
  decompresses whole. Cardhoarder's prices are tix, though MTGJSON labels them "USD". `Meta.json` says whether there's a new day, so a rerun costs one request.
- Daily price snapshots, Riffle's own price history: `riffle ingest prices` (and `riffle sync`) fetch every set's
  TCGplayer price file from tcgcsv.com for everything it carries except comics, 92 of its 94 categories (card
  games, miniatures, board games, and supplies), one file at a time and once per day, into
  `~/.local/share/riffle/tcgcsv/daily/<day>/<game>/`, and keep each Magic printing's Scryfall prices from the
  bulk file already downloaded, in `scryfall/daily/<day>.jsonl.gz`. Files are stored as the sources returned
  them. Magic, Flesh and Blood, and One Piece are looked up on tcgcsv by name; every other category is named by
  its slug (`yugioh`, `warhammer-box-sets`), and each game is a progress step of its own. A run stays under 9,000
  requests, tcgcsv's limit being 10,000 a day.
- CI on GitHub Actions for every push to `main` and every pull request: `ruff check`, `ruff format --check`,
  and the test suite on Linux and macOS with Python 3.12, 3.13, and 3.14 (the versions `requires-python`
  allows).
- `mypy src` runs in CI; the code type-checks clean.
- Postgres: `riffle db up` starts a local Postgres 18 with Docker Compose (`compose.yaml`) and waits until
  it's healthy; `riffle db upgrade` applies migrations; `riffle db status` shows the server and schema
  revision and exits 1 if the database is unreachable or behind. Migrations (Alembic) ship inside the
  package. The first one creates `games` with Magic, Flesh and Blood, and One Piece.
- `database_url` config key, default `postgresql+psycopg://tcg@localhost:5432/tcg`. The password comes
  from `~/.pgpass`, never from config; `riffle init` shows the URL.
- Database tests against a separate `tcg_test` database, recreated each run, each test rolled back. They
  skip when no Postgres is reachable; CI's Linux jobs run them against a `postgres:18` service.
- Dependencies: SQLAlchemy, psycopg (with its bundled libpq), Alembic.
- A dev container for GitHub Codespaces (`.devcontainer/`): Docker, Rust, a pinned uv (so `uv sync` builds
  the core's Python package), the GitHub CLI, and an SSH server for `gh codespace ssh`. Creating a codespace installs the project and a database password; every start
  brings Postgres up and migrates it, so the database tests run there instead of skipping.

### Removed
- **Breaking:** `riffle ingest mtgo` (`--days`, `--delay`, `--max-events`) and giving up on MTGO events. A run
  that asked for pages as fast as a second apart got them stripped, and nothing an index listed was kept once a
  run ended. The trickle below replaces both; `mtgo-misses.json` moves into its owed list on the first run.
- **Breaking:** the DuckDB card catalog (`~/.local/share/riffle/mtg.duckdb`) and its loader, and DuckDB as a
  dependency. Postgres holds the only catalog; delete the old file by hand.
- **Breaking:** `riffle ingest tcgcsv` and the daily price-archive download. tcgcsv.com took the archive down
  (September 2026) and asks clients to fetch price files individually instead; the snapshots above replace it.
  `riffle sync --offline` still keeps the Scryfall prices, which need no request.

### Changed
- The browser tab shows the logo itself, purple and orange arches with nothing behind them, drawn as
  large as the icon's square allows so it reads at 16 pixels; it was the arches on a deep purple
  square. A phone's home screen shows them on white, since a phone fills a transparent icon with
  black.
- The README's setup works for anyone: it names what you need (Python 3.12 or newer, uv, git, and
  Docker), downloads the code first, and no longer assumes the author's own folders.
- The picture a shared link to the website shows is `link-preview.png`, named for what it is (it was
  `og.png`, after the Open Graph tag that names it), drawn at twice the size the apps ask for, 2400 by
  1260, so it stays sharp on high-resolution screens, with the logo and name inside the square some
  apps crop from its middle. `scripts/art/github-preview.png`, 2560 by 1280, is the same picture at the
  2:1 shape GitHub uses for a repository's preview, to upload in the repository's settings.
- The README opens with the logo and name centered, larger, and linked to the website,
  as Gymnasium's README does, and then "Riffle is a free, open-source tool for trading card game data
  and math." The mark beside the name is as tall as its R: the same three arches as the favicon,
  larger, so the logo is one shape at every size. The large drawing of the shuffle is gone from the
  README (`banner.svg` and `shuffle.svg` are removed), and a shared link shows the
  logo and name centered.
- The README opens with what Riffle is: "Riffle is a free, open-source tool for the
  math of trading card games, and shows its work." What sets Riffle apart is the math shown in full,
  not the prices or the decklists it collects. The README then lists what Riffle does so far. The
  banner and the social card show the logo and name beside the large drawing, which is now the arch
  of cards alone, with nothing under it.
- A watch's log is a file a month, `<store>/watch/<month>.jsonl`, and a run reads only what its rules
  need. Each store's log had been one file, read whole at every firing and walked once for each list:
  a Cardmarket firing took 41 seconds a week in, about 7 more each day, and on 2026-10-04 33 of its 288
  firings didn't run. Now a run reads the months from 30 days back (two files, three on 1 and 2 March),
  each list's checks sorted out in one pass; what it needs from before that (each list's last check,
  and when each list it got in the last year could first have been online) comes from a small summary
  each month gets once it's out of those 30 days, `<month>.summary.json`. On a copy of Cardmarket's log
  of 2026-10-05, 85,290 checks, a firing's reading went from 38.4 seconds to 0.9, every list's schedule
  the same. The first run of each watch after updating moves `<store>/watch.jsonl` to the month of its
  last check, `watch/2026-10.jsonl`; a move cut off is finished by the next run. A summary missing or
  unreadable is made again from its month. `riffle check` reads every month and names the file and line
  it can't read (`cardmarket/watch/2026-11.jsonl: line 4,012 isn't JSON`).
- The README and the package's description say what Riffle is for, card game analytics on data it
  collects itself, and link the website.
- Riffle's own tables link a card by a name a note can have: the front face without the characters a file
  name can't hold, shown under the card's own name (`[[Fire|Fire // Ice]]`, `[[Summon Bahamut|Summon:
  Bahamut]]`). The buy table, Not on MTGO, the collection summary and the version logs wrote the full name,
  and a link with `/`, `:` or `"` in it could never open a note. Card names are read in that form too, so a
  buy line linking `[[Summon Bahamut|Summon: Bahamut]]` is priced, and `riffle own` takes `Summon Bahamut`.
- The sync writes a generated note only when what it says changes: the notes no longer carry
  `generated: <date>`, which made every sync of a new day rewrite all of them, 4,492 notes and 33.6 MB through
  the sync service. A second sync on the same Scryfall day writes none; the first sync of a new price day
  still rewrites most, since their prices move. Each note is written whole, to a temporary file renamed over
  it, so a sync service or Obsidian never reads half of one.
- The sync no longer appends to `_log/prices.md`, which grew by a line a buy card a day and was read whole by
  every sync; `riffle prices log` prints the same history from the store. The first sync ends the log with a
  line saying so, and the summary line drops `prices logged`. Buy lines are no longer read by the sync, so an
  unmatched one is reported by `riffle prices log`.
- The sync saves the state its version logs diff against once, after the last deck, instead of after each
  deck whose list changed (up to 9 MB, written thousands of times a day when many lists changed); a run cut
  off partway still saves the logs it appended.
- Listing the deck notes, finding buy lines and `riffle sync --watch` never walk into `_generated/` and
  `_log/`, which held thousands of files only to be skipped.
- Own and buy are `✓` and `○`, apart by shape, in the notes and in `riffle own`; they were a green and a red
  square, apart only by color.
- The MTGO trickle paces itself by how mtgo.com answers. mtgo.com builds a page when it's first asked for; a build
  past about 30 seconds answers with a page without lists or a redirect to `/decklists`, and the page is ready for
  the next request for under an hour (of 104 failed answers to 2026-10-02, 38 took 29.5 to 31.5 s; of 246 whole
  ones, 1; of the failures that took 19.5 s or more and were asked again within the hour, 14 of 21 came back
  whole). A retry waited an hour and went after every event never asked for, so 37 of the 42 failures at 30 s were
  never asked again. Now a page that fails (empty, redirected, or no answer) is asked again at each of the next
  two runs, ahead of everything else while it's under an hour old, and only after three failures in a row waits
  the hour, doubling to a day (a week for one over 30 days old); a retry saved by an earlier build waits as it
  would have. Only a 429, a 403 or a `Retry-After` pauses the job, for as long as mtgo.com asks, else 3, 6 or 12
  hours as before; the pause says why (`paused until 08:00 MDT: mtgo.com answered 429`). Pages a run start at 1
  and rise by one after each run whose every answer is whole, up to the ceiling of 5 requests in 15 minutes, and
  fall only on a pause; before, 144 whole answers in a row raised a level and any stripped canary paused for
  hours. An empty answer on a retry in its round is believed only when a page fetched whole in the last half hour,
  not today's event, comes back whole again (the canary, found in the request log); a canary that fails ends the
  run, and nothing counts against the page. An event is asked for only once it's as old as its kind's youngest
  whole answer (`mtgo-ages.json`, learned from events fetched whole under 3 days old; on 2026-10-02 a league 5.4 h
  after its date began, UTC, a challenge 9.6 h, a qualifier 30.7 h). While the sweep back through the indexes goes
  on, the events never asked for are taken newest and oldest in turn. Each run's line reads
  `2 new events (1 on a retry) · 0 missed · 13640 owed, 12900 due, 7 too new to ask · 3 pages a run`;
  `riffle mtgo status` shows the learned ages, why a pause, and each month not read yet.
- MTGO events are kept under `mtgo/<year>/<month>/`, written whole or not at all; the first trickle run moves
  the events kept in `mtgo/` itself there (a rename each), and `riffle meta` reads only the months `--days`
  reaches. `mtgo/raw/` stays as it is.
- The notes folder is a setting of its own: `notes`, the folder in the vault that holds `mtg/`, relative to the
  vault (`"games/tcg"` by default), and `vault` names the Obsidian vault itself again. Before, Riffle joined
  `tcg/mtg` onto `vault`, so since the notes moved to `games/` on 2026-09-30 `vault` had to name
  `~/atelier/library/games`. A config with no `notes` line is still read the old way, its notes in `<vault>/tcg`,
  and `riffle init` and every sync say what to change: `set vault = "~/atelier/library" and add notes =
  "games/tcg"`, the vault found as the folder above holding `.obsidian/`. `riffle init` shows both settings, and
  a sync that finds no `mtg/` folder says to set `vault` and `notes`.
- A watched list is asked at every firing until 14 gaps between its publishes are seen
  (`lateness.LEAST_GAPS`); only then is it asked by the far interval learned from its shortest gap. Before, one
  gap was enough: a day's gap gave a list 3 hours between checks after a dozen clean ones, and on 2026-09-30
  Cardmarket published a second guide 7 hours after its first. A list still learning says so after its result
  (`no new guide since the last one kept; asked at every firing until it has 14 gaps, 2 so far`), so a list
  that never learns is seen. The extra checks are conditional requests answered without a body.
- Every other download that isn't whole is set aside in `<store>/aside/` once a publish, not dropped, and asked
  for again: Card Kingdom's and Mana Pool's lists (gzipped, as before), Cardmarket's guides, GoatBots' prices and
  yearly archives, tcgcsv's price files, set lists, categories and `last-updated.txt`, and MTGJSON's 90-day file.
  A publish is named by its stamp, else its ETag; with neither (Card Kingdom sends no ETag, and a sync keeps
  none), a copy the same byte for byte as one set aside isn't kept again. `tcgcsv mtg: 451 of 452 sets kept; set
  23 failed (not the expected JSON; set aside as tcgcsv/aside/mtg-23-<UTC time>.json), asked again next run`.
- GoatBots' card definitions are kept by the watch, every publish, instead of by the sync replacing
  `goatbots/card-definitions.zip`, which stays as it was; the sync's step is `GoatBots years`.
- A file of MTGJSON's (AllPricesToday included), a set of GoatBots' definitions or a Cardmarket product list that
  isn't whole (not xz, not its `.sha256`'s, not the JSON it should be, not a zip) is set aside in `<store>/aside/`
  once a publish, not dropped, and asked for again: `…; set aside as mtgjson/aside/AllPrintings-<UTC time>.json.xz,
  asked again next run`, then `…; a copy of this publish is set aside already as …`.
- A watch asks for a list from when it goes online, not from when it's made: each list's lead is measured to the
  earliest it could have been online, the last check that didn't get it, and goes below zero when its lists go
  online after they're expected. MTGJSON makes each build about 06:12 UTC and serves it after 13:00, so from its
  18th build (about 2026-10-16) its watch waits through the morning instead of asking at every firing until the
  build is up, about 95 requests a day: `next asked 10:32 UTC; its next list expected 06:12 UTC, online from
  about 12:57 UTC`. tcgcsv's and Cardmarket's lists go online seconds after they're made, so theirs stay as they
  were. A list that goes online sooner than any before is found when the window opens or at a far check, and
  nothing is lost; a list with no checks logged counts as online when made.
- Every MTGJSON build is kept, even for a day a kept 90-day file covers: the two disagree about the same day in some
  cards. The sync runs MTGJSON's and GoatBots' watches once each, then keeps what isn't a daily list: MTGJSON's
  90-day file when a day is missing (counting the days kept in runs), and GoatBots' card definitions (after a new
  list) and yearly archives, each under its store's lock.
- The sync runs tcgcsv's and Cardmarket's watches once each, whether or not a list is due, instead of fetching
  them itself; each takes its store's lock, so a sync and a job never fetch the same store at once. Cardmarket's
  20-hour wait before asking again goes: a guide's ETag says whether it's new.
- `riffle check` calls a list late once the time since its last list is more than its margin times the longest gap it
  had in the 30 days before that list. Each list learns its own margin: at least 1.25, raised to the least value that
  would have raised at most one alarm on its own gaps over the last year, so an irregular list isn't called late for
  being irregular. Nothing is judged before 14 gaps (`lateness judged from 14 gaps, 3 so far`). It was three times the
  median of the last 14 gaps, which on GoatBots' 3.7 years of publishes caught neither of its two late ones; the new
  rule catches both, with no false alarm.
- `riffle watch`, which resyncs the vault whenever a deck note is saved or a ManaBox export lands, is now
  `riffle sync --watch`: `riffle watch <store>` keeps a store's price lists, and 0032 extends it to every source.
- The sync's Card Kingdom and Mana Pool steps keep every new list the way `riffle watch` does, instead of
  one a day under `daily/`; the lists already kept there stay. A list is asked for with gzip, about a seventh of its
  size, and with the ETag of the last one kept, so Mana Pool answers 304 when nothing is new; Card Kingdom, which
  sends no ETag, is hung up on once the list's first bytes show it's kept. Python 3.12 and 3.13 get zstd from
  `backports.zstd`; 3.14 has it built in.
- Riffle writes UTC and prints local time. The job logs (`sync.log`, `mtgo-trickle.log`) give each run's date and
  time in UTC, and their step times are UTC; they were the Mac's time. On a terminal, `riffle mtgo trickle` and
  `riffle mtgo status` show a pause in the Mac's time with its zone, `riffle schedule` says the zone its times are
  in, and `riffle watch` shows the zone. The generated notes and version logs are dated by the UTC date.
- A step can end in a warning: a yellow `!` on the terminal, a `warning:` line in the log. It doesn't make the
  command exit 1.
- A Cardmarket game not played that has no guide is noted on its step and asked for again every run, instead of
  being skipped without a word; after seven runs in a row it's a warning. Every game's guide is kept, played or not.
- CI's coverage floor goes from 75% to 90%, held by the Linux jobs, which run every test against Postgres; the
  suite is at 94%. The macOS jobs skip the database tests, so they run without a floor.
- MTGO decklists come in as a trickle: a launchd job (`riffle schedule trickle`, beside the daily sync job) runs
  `riffle mtgo trickle` every 10 minutes, all day. Each run asks for 1 to 3 pages, 5 seconds apart, and never more
  than 5 in any 15 minutes; about 430 pages a day at full pace. It reads this month's index hourly and sweeps back
  through every earlier month's for every format, and every event an index lists that isn't stored goes on an
  owed list (`mtgo-owed.json`), tried on every run while under 30 days old, then weekly, and never dropped;
  `riffle mtgo forget <slug>` drops one by hand. An empty answer is believed only after a stored event, asked for
  again, comes back whole; stripped too, or a 429, means throttled: nothing counts against the event, the job
  pauses 3 hours (6, then 12, if it happens again within a day) and comes back a page slower, then speeds up a
  page after 144 whole answers in a row. A 404 or a redirect is an ordinary miss. Every request is logged
  (`mtgo-requests.jsonl`: UTC time, URL, status, size, time taken, how it was read), and each fetched event keeps
  the page's whole data object, gzipped, in `mtgo/raw/`. `riffle mtgo status` shows the pace, any pause, recent
  requests, what's owed by month, and how far back the indexes have been read. Lists that won't parse exit 1;
  a throttle doesn't.
- `riffle ingest mtgo` tells mtgo.com's throttling apart from missing data. Throttled, the site answers with
  stripped pages instead of errors, which read as empty months and unpublished lists, so a long backfill silently
  lost whole months. Now an index listing no events is a failure unless its month began under two days ago, and an
  empty event page is "not published yet" only for an event under three days old; older, it's reported as empty,
  fails its step, and is retried next run. Three bad answers in a row pause the run for 30 s, then 60 s and 120 s
  after later streaks, and a bad streak after that stops it with exit 1. Months and events go newest first, event
  pages get 60 s to answer instead of 20, and the summary prints even when a step failed.
- `riffle decks` sizes each column to its longest value, so a long slug no longer pushes its row out of line.
  Widths count terminal cells, so accented and wide characters line up too, and a format or status left empty
  or written as a list no longer stops the command.
- **Breaking:** a failed step no longer stops `sync`, `ingest scryfall`, `ingest prices`, or `ingest mtgo`:
  the command finishes what it can, then names the steps that failed and exits 1. A failed Scryfall download
  is reported instead of ending the sync with a traceback, and the sync carries on with the last download.
  The scheduled job's last exit (`riffle schedule`) now shows whether anything went wrong.
- `riffle watch` reports a failed resync and keeps watching.
- **Breaking:** `own`, `price`, `legal`, `export`, and `sync` read cards from Postgres, which must be running,
  migrated, and loaded (`riffle db up`, `riffle db upgrade`, `riffle ingest scryfall`). Each command reads one
  read-only snapshot; when the catalog can't be read, it says what to run and exits 1. Names load once; a
  collection's or deck's printings, prices, and rules load in one query each, through indexes. Cards are keyed
  by Riffle's `card_id` instead of Scryfall's oracle ID. Cards and printings Scryfall stopped listing are left
  out. Where cards share a name, a real card beats a token, emblem, or Art Series card, then the one with
  more printings wins. `riffle sync --offline` gives the same notes as before, apart from the fix below.
- The Postgres load's step is now "card catalog", its progress total the printing count of the last load.
  A failed load keeps the last one; commands carry on with it.
- `riffle ingest scryfall` records when the bulk file was downloaded (`downloaded_at` in `bulk-meta.json`);
  the first run after this change downloads the file again.
- `riffle ingest scryfall --force` reloads the Postgres catalog as well as downloading.
- Tests run with their own config and data folders and a database URL nothing listens on, so no test can
  touch real files or the real database.
- Long-running commands (`sync`, `ingest scryfall`, `ingest prices`, `ingest mtgo`) show their steps as they
  happen. On a terminal, a running step has a spinner; a purple bar of braille dots that fills one dot at a
  time, glides toward its count, and has a spinner sweeping through it, with its percentage; its count (or bytes
  and speed); and the time so far, then about how long is left, or how long it has been waiting once it goes 10
  seconds without progress. A step with no total shows a braille snake crawling along the track. A finished step
  becomes a line with a green ✔ (red ✘ if it failed), its result, and how long it took. Anywhere else, as in the
  scheduled job's `sync.log`, nothing animates: a dated line starts the run and a timestamped line ends each step.
- `riffle ingest mtgo` reads every month's index before fetching events, so each format's progress has a
  total, and an event linked from two months is fetched once. One line per format replaces one per event.
- Rich, already installed with Typer, is a declared dependency.
- CI ends with one job, `CI passed`, that succeeds only when every other job did. `main` requires it, so a
  pull request set to auto-merge merges itself once CI is green, and nothing reaches `main` without it.
- CI's test job is split in two: Linux with a Postgres service, macOS without (its runners have no Docker).
- `.env`, which holds the local database password for Compose, is ignored by git.
- **Breaking:** the project is now Riffle (github.com/riffletcg/riffle). The package and command are
  `riffle` instead of `mtg`, config lives in `~/.config/riffle/`, data in `~/.local/share/riffle/`, and the
  launchd job's label is `gg.riffletcg.riffle-sync`. Nothing is migrated automatically: move the old
  config and data directories, remove the old job, and set the schedule again. Behavior is otherwise
  unchanged; generated notes name `riffle sync`, and requests identify as `riffle/<version>`.
- `tests/test_sync.py` formatted with `ruff format`; the whole repo now passes the format check.
- Development Python pinned to 3.14 in `.python-version`: `uv run` and the CI lint job use it; the test
  matrix still covers 3.12 through 3.14.
- Type fixes found by mypy: code that uses a card's oracle id now receives it as a definite string instead
  of re-reading an optional field, and `riffle sync` no longer reuses one variable for the price archive and
  the sync result.

### Fixed
- A CSV in Downloads named like a ManaBox export but not one was read as the collection: on 2026-10-05 the
  sync took a list of corrections, `ManaBox_Collection-5-fixes.csv`, found no Name column, read no cards
  without a word, and rewrote every deck note and card note as owning nothing. An export is a CSV with a
  Name column. The sync passes over any other, saying `collection: not picked up: … isn't a ManaBox export
  (no Name column)`; `riffle ingest manabox` refuses one; and a collection already kept that isn't an export
  fails the sync's vault step, writing no notes, while every other command exits 1 saying so.
- A card note whose name has an accent was deleted by the sync that wrote it, when the old note's name spelled
  the accent decomposed (u and a combining mark rather than ú): macOS opens either spelling as one file,
  but the names compared as different, so the note was pruned as unlinked. 57 notes went this way on the first
  sync of 0049. Note names and link targets are compared with their accents composed, and a card name in
  either form resolves.
- A card whose name has a slash inside it (`Summon: Choco/Mog`, `SP//dr, Piloted by Peni`) couldn't be found
  even by its full name: the slash was read as MTGO's way of writing a split card (`Fire/Ice`) before the
  name was looked up. The name is looked up first.
- A sync service's conflict copy of a deck note (pCloud's `[conflicted]`, Dropbox's and Nextcloud's
  `conflicted copy`, Syncthing's `.sync-conflict-`) was read as a deck of its own. Conflict copies of deck
  notes and version logs are no longer read, and the sync names each: `sync-conflict copies, not read; merge
  each by hand: …`. Those in `_generated/` are deleted, as before, since the notes are rebuilt.
- `riffle decks` printed a `status` column deck notes stopped having on 2026-09-29.
- A card's price was its cheapest paper printing of any kind, so a gold-bordered World Championship
  copy, a Collectors' Edition or 30th Anniversary one, an art card or an oversized one set it: Ancient Tomb
  was $56.21 (its 1999 World Championship printing) against $123.01 for the cheapest that can be played,
  and nearly every Commander list's "still to buy" was low, by up to about $175 (C48). A price is now the
  cheapest printing that can be played: not gold- or silver-bordered, not from a memorabilia set, not
  oversized. A card with no such printing (an Un-card, a plane, a scheme) keeps its cheapest; one whose
  playable printings have no price has none, and is named among the cards without a price. Measured on
  the catalog of 2026-10-02: 188 cards' prices change, none down; 124 rise by half or more (Gaea's Cradle
  $302.69 to $1,627.48) and 7 lose theirs (Black Lotus and Mox Sapphire among them).
- tcgcsv's request budget was per run, so two runs on one day could ask for 9,000 each, past tcgcsv's 10,000 a
  day (audit C13). Every request, the watch's checks too, is now counted under its UTC day in
  `tcgcsv/requests.json`, and a game's prices wait for the next day when they'd take the day past 9,000.
  Products ask only what the day leaves, and while the day's prices are still to come they leave room for them:
  the most a price day took lately and the last day's checks.
- A notes folder without `mtg/` no longer fails the sync. Riffle reads decks from `mtg/` only for now, and a user
  who keeps only One Piece, FaB or Yu-Gi-Oh! lists had every sync fail with `no deck folder at …/mtg; set vault
  and notes in <config>`, advice that was wrong for settings that were right. The sync now says `vault: no MTG
  decks in <notes>; Riffle reads MTG decks only for now`, writes nothing in the vault, and exits 0 if nothing
  else failed. A notes folder that doesn't exist still fails, naming it: `vault: no notes folder at <notes>; set
  vault and notes in <config>`, with nothing written. The default config and the README say the notes folder
  holds a folder per game.
- A month whose MTGO index listed no events is a failed try, retried like an event, not the month's answer
  (unless the month is under 2 days old). Before, a 30-second answer from mtgo.com was saved as an empty month
  and never read again, and three in a row ended the sweep at 2022-09: eight months were saved that way. The
  first run forgets them (`forgot 8 months saved as listing no events: 2025-02, …; each is read again`). The
  sweep now ends only on three months in a row each believed empty on three different days, and the next older
  month is still asked once a week. An index answered from another page is a failed try too: before, a
  redirect to `/decklists` would have been read as that month's list.
- One list's unexpected error no longer ends its store's watch. The step fails naming the error, the
  traceback goes to `errors.log`, the lists after it are asked, and the ETags kept are saved however the run
  ends. Card Kingdom's and Mana Pool's watch is now the one every store uses, so its log entries say how long
  each check took, and a list after one that got no answer reads `not asked: Card Kingdom gave no answer`.
- A Cardmarket guide kept both a day (`daily/`, before 0033) and as a list (`lists/`) counts as one publish,
  not two a gap of nothing apart. The gap of nothing kept the 21 older games' guides asked at every firing by
  accident, until the pair was 30 days old, and it put them in `riffle check`'s lateness as a gap of zero.
- `riffle mtgo trickle` no longer stops for good on a page whose name holds no real date. mtgo.com listed
  `premodern-league-2026-09-3111007` (31 September) on 2026-10-01; it joined the owed list, and from the next
  run every run ended in `ValueError: day 31 must be in range 1..30` before asking for anything. Such a name
  isn't an event's now, so an index's copy of it is never owed (the run and `riffle mtgo status` say which
  names an index listed that way). One already owed is set aside at the next run: moved, with its fields,
  the time and the reason, to `mtgo-owed-set-aside.jsonl`, and named in the run's output. And an owed event
  that can't say when it's due for any other reason fails alone: it's left out, the rest are fetched, the
  run names it (the traceback goes to `errors.log`) and exits 1. `riffle mtgo status` no longer fails on
  such an event either.
- A file with no stamp (no `Last-Modified`, or none in a list's first bytes) is set aside once a publish, named by
  its ETag, instead of at every firing with its ETag never saved: had MTGJSON stopped sending `Last-Modified`, its
  catalogs would have put a whole build in `mtgjson/aside/` every 5 minutes, up to about 124 GB a day.
- A Scryfall bulk file served broken at every refresh is set aside once a publish, not at every try (twice a day):
  a later broken copy is recorded in `scryfall/bulk/checks.jsonl`, with its SHA-256, size and why, and deleted.
- Cardmarket's Cyberpunk (game 23, from 2026-08-27) and Gundam (24, from 2026-09-01) guides were never kept:
  Riffle's Cardmarket games were a list written before Cardmarket added them. The first look finds both.
- A list under 512 bytes couldn't be kept as a difference: zstd refused the window asked for. A difference's window
  is now at least zstd's smallest, 1 KiB.
- A list kept already under its stamp, by a run cut off before it said so, is found and not kept a second time;
  another list under the same stamp is refused.
- Scryfall's second bulk file of a day is downloaded. Scryfall publishes about twice a day (09:05 and 21:05 UTC on
  2026-09-28), and a refresh skipped any file for a day it already had; the step is now `Scryfall default cards`,
  current only when that very file is kept. Each download no longer deletes the file before it, or one set aside
  as unreadable: the file kept before, `default-cards.jsonl.gz`, moves into `scryfall/bulk/default_cards/` on the
  first refresh, named by its publish time from `bulk-meta.json`.
- tcgcsv keeps each set's price file as it arrives. One set that failed voided its whole game, and the next run
  asked for every set again, against tcgcsv's rule of never fetching a file twice; now the game's step fails
  naming how many it lacks (`451 of 452 sets kept; set 23 failed (HTTP 500), asked again next run`), and the next
  run of the same tcgcsv day asks only for those. tcgcsv publishes about 20:05 UTC, so its day spans both daily
  syncs. A game with every set is gzipped, sorted by set; one tcgcsv's day passed before it was whole is gzipped
  as it stood, with `missing.txt` naming the sets it never got. Each line gains the set's fetch time and its
  file's `Last-Modified` (UTC). A set whose file is from tcgcsv's next refresh goes under that day, and the run
  carries on under it, warning what the old day lacks; one with no `Last-Modified` goes under the run's day, and
  the step says so. Once tcgcsv gives no answer, the rest of its games fail at once (`not asked: tcgcsv gave no
  answer`) instead of each waiting out its retries, up to about 4¾ hours. A game that fails any other way, a
  disk error included, no longer skips the games after it.
- GoatBots' whole archive for a year that's over is kept as the year's only if it runs to Dec 31 and holds every
  day of the partial archive kept during the year. One short of that says what it lacks and is asked for again
  next run, a warning after seven runs in a row; it's kept too, as `<year>-short-<UTC time>.zip`, when it has a
  day no archive of the year kept has, so nothing is lost if the whole one never comes. The partial archive is
  kept beside the whole one, not deleted. A year GoatBots had no archive for is asked for again a week after it
  said so, not never; `<year>.none` holds the day.
- `riffle check` also names tcgcsv sets kept under a day from a later refresh, notes the games not finished, and
  names GoatBots whole-year archives short of Dec 31.
- The MTGO trickle waits up to 60 seconds for a month's index, as it does for an event page, not 20. An old
  month's index runs to about 300 KB and took up to 15 seconds to come back; 16 of the first 58 reads ran past
  20, and each one ended its run with nothing else asked.
- An MTGO event that keeps missing no longer holds up the trickle. Owed events went newest first, and one under
  30 days old was asked again on every run, so a new event that redirected took one of each run's two pages; with
  the index sweep taking the other, the trickle stored nothing. Events never asked for now come first, newest
  first, and retries get only the pages left over. A retry waits an hour after its try, doubling with each try up
  to a day, and a week once it's 30 days old; nothing is dropped. `riffle mtgo status` counts the events never
  asked for and those to retry, and lists the newest 10 retries with what each last came to, how many times it
  was asked, and when it's next due.
- Card Kingdom's and Mana Pool's lists are dated by their own stamps, Card Kingdom's `created_at` (read as Pacific
  time) and Mana Pool's `as_of` (UTC), not by the Mac's date. A run after midnight kept the day before's list under
  the new day, and the new day's own list was never asked for. A list for a day already kept isn't kept again, and
  one Riffle filed under the wrong day before is moved to its own day, or set aside in `<store>/aside/` when that
  day has its list. A list with no readable stamp is set aside there too, never under a day, and its step fails.
  Each list's step says when the store made it.
- The price log is dated by the day of the Scryfall prices the catalog holds, not the Mac's date. An offline
  `riffle watch`, `ingest manabox` or `sync --offline` after midnight logged the old prices under the new day, and
  that day's real sync then logged nothing. The sync's summary says the day.
- An empty answer is no longer kept as a day: a Card Kingdom or Mana Pool list with no rows, a Cardmarket guide
  with none, a GoatBots price file of `{}`. Empty GoatBots card definitions no longer replace the kept ones. Each is
  noted in its store's `empty-answers.json` and asked for again every run; once a list has answered empty for a
  day, a warning says so, without failing.
- Cardmarket's download server answers 403, not 404, for a guide it doesn't have; that now counts as no guide, so
  a game Cardmarket stops publishing no longer fails every sync. A 403 for a file it has served before fails its
  step as a possible block.
- Two runs no longer overlap. `riffle sync`, `riffle ingest prices`, `riffle ingest scryfall`, and the resyncs of
  `riffle watch` and `riffle ingest manabox` take turns: a second run waits for the first, saying which run it's
  waiting for and since when. They shared download names, the price log and `sync-state.json`, so one run could
  delete the other's download or leave a price list mixed from two. The ManaBox copy and `sync-state.json` are now
  written whole or not at all.
- One bad note no longer stops the vault half of every sync. A note that isn't UTF-8 is skipped and named on a
  failed step, and its deck's generated note is left as it was; an unreadable `sync-state.json` is set aside and
  each deck's version log starts again from a baseline; `riffle watch` keeps watching after any error, not only a
  failed step. A vault path with no `tcg/mtg` folder fails the sync saying where to set it, instead of building an
  empty vault there and reporting success.
- One price source's trouble no longer ends the sync or sends it offline. The network wait goes on as soon as any
  source answers, so Scryfall alone being unreachable fails only Scryfall's steps. An error no source expects
  fails only that source's steps, with the traceback in `~/.local/share/riffle/errors.log`, and the rest still run.
  These used to end the sync: a tcgcsv group list without whole-number IDs or a tcgcsv file that isn't UTF-8 (the
  game's step fails), a negative or non-numeric Retry-After (the usual backoff is used), a `database_url` that
  can't be used (the catalog step fails naming the config file, and the prices are still kept), a Scryfall bulk
  file cut short (set aside, and downloaded again by the next online sync), and an unreadable `bulk-meta.json`
  (counted as missing, so the bulk file is downloaded again).
- Lines a command prints while its steps run, such as `riffle ingest mtgo`'s report, the tcgcsv request count,
  and `riffle sync`'s summary and warnings, print above the progress display instead of onto its last line.
  typer.echo wrote to the terminal underneath the display rather than through it, and the line printed for a
  finished step brought back that step's last bar, so a stale progress line was left behind with the next line
  joined to it. Clearing the display when a command ends (below) wasn't the cause.
- `riffle sync` and `riffle ingest scryfall` download Scryfall's bulk file whenever Scryfall has published one for
  a newer day than the one kept. They used to skip a download under 24 hours old, and a job run at the same time
  each day starts a few seconds short of that, so every other day's file was skipped, and with it that day's
  Scryfall prices, which can't be fetched again, and that day's catalog load. Each run now asks Scryfall's bulk
  index, one request, what it last published.
- A category tcgcsv lists but has no set list for (its groups answer 404, as My Little Pony's does) is skipped
  and noted on its step instead of failing every sync; Magic, Flesh and Blood, and One Piece still fail. The live
  progress display also clears itself when a command ends, so a step that failed last can't leave its spinner line
  behind.
- An answer cut off partway is a failed step, retried the next run, like any other failure. A tcgcsv answer cut
  off partway, chunked or short of its Content-Length, raised an error that stopped `riffle sync` and
  `riffle ingest prices` outright, skipping the rest of tcgcsv's games and everything after them; a timeout or
  dropped connection while reading one stopped the rest of tcgcsv's games; and a Scryfall bulk file that ended
  short of its Content-Length was kept as if whole. Any connection error before an answer, and a garbled status
  line, is retried like a dropped connection.
- Art Series cards ("Sol Ring // Sol Ring", about 2,200 of them) no longer count as the real card. The DuckDB
  catalog folded them onto it along with Secret Lair reversibles, so an art card in a collection counted as
  owning the card, its price could become the card's cheapest, and, as the newest printing, it replaced the
  card's color identity (then empty) and type line: a Commander deck could pass the color-identity check with
  an off-color card. About 5,500 cards were affected.

## [0.3.0] — 2026-09-23

### Added
- `mtg ingest tcgcsv`: daily TCGplayer price archives from tcgcsv.com, every game in one file per day,
  stored as downloaded under `~/.local/share/mtg/tcgcsv/archive/`. `--since 2024-02-08` backfills the whole
  archive; already-stored days are skipped, unpublished days are retried next run. `mtg sync` fetches the
  last few days, so the scheduled job keeps the archive current.
- `mtg schedule` is now a command group: `mtg schedule` / `show` (times, next run, loaded, runs,
  last exit, log), `set 07:00 19:30` (several daily 24-hour times, validated), `remove`.
- `CHANGELOG.md`.
- Tests: scheduling (fake launchctl), DuckDB catalog against an in-memory table, decklist / vault /
  file-ingest edge cases, and many more legality and MTGO cases — table-driven with
  `pytest.mark.parametrize`.

### Changed
- **Breaking:** `mtg schedule --at HH:MM` → `mtg schedule set HH:MM`; `--remove` → `remove`.
- The launchd plist is written with `plistlib` instead of a string template.
- MTGO ingest paces the monthly index requests as well as event pages (long backfills).
- `ruff check src tests` is clean: Typer's `Option`/`Argument` defaults are allowed in config, ambiguous
  single-letter names renamed, long test strings split. No behavior change.
- Resolving a collection loads every printing in one query and looks rows up in memory, instead of one
  query per ManaBox row (twice per row in the collection summary). `mtg sync --offline` went from 6.0 s to
  0.24 s on a three-deck vault.
- Owned counts are computed once per sync instead of once per deck.
- Clearer code in a few places: the deck-price builder, decklist set codes, and pairs that must line up
  one-to-one now fail loudly (`zip(strict=True)`) instead of silently truncating.
- One HTTP layer (`net.py`) for Scryfall, mtgo.com, and tcgcsv: the same User-Agent everywhere, retries on
  stalls and server errors, and a wait on 429 — for `Retry-After` when sent — as Scryfall requires. Client
  errors like 403 fail at once instead of being retried.
- Downloads stream to disk with a live size on a terminal (tcgcsv archives, the Scryfall bulk file); the
  scheduled job's log gets plain lines. A bad Scryfall download no longer replaces the last good file.

### Removed
- `analysis/mana.py`: stubs that were never implemented. Mana analysis is listed as not started in DESIGN.
- **Breaking:** sealed precon lists (`precons/`) and the `precons` config key. A precon counts as owned
  only once it's scanned into ManaBox, so nothing is ever counted twice. `mtg init` flags a leftover
  `precons` line; it's otherwise ignored.

### Fixed
- Maybeboard / Considering / Tokens sections in a decklist were counted as deck cards, so `mtg own`
  listed cards you were only considering. They're skipped now.
- Zero-quantity lines are skipped instead of added as entries.
- A byte-order mark at the start of a Windows-made list no longer corrupts the first card name.
- A heading like "Important notes" no longer passes for the "Moxfield import" heading.
- Arena CSVs with blank or zero counts no longer error or add empty holdings.
- Invalid schedule times (`7pm`, `25:00`) are rejected instead of crashing or writing a broken job.

## [0.2.0] — 2026-09-21

The file-based rewrite.

### Added
- Scryfall bulk ingest (JSON Lines) into DuckDB, keyed by `oracle_id`.
- ManaBox collection ingest (newest export picked up from ~/Downloads), sealed precons, Arena lists.
- `mtg own`, `price` (paper + MTGO tix), `export` (Moxfield, ManaBox, MTGO, Arena, TCGplayer;
  owned printings pinned), `sync`, `watch`, `schedule`.
- Obsidian output: `_generated/<deck>-data.md`, `_log/` prices and list versions.
- `mtg legal`: format legality, copy limits, deck size, sideboard, commander color identity;
  playset eligibility.
- MTGO decklists: `mtg ingest mtgo` (leagues, challenges, showcases; `-f all`), `mtg meta cards /
  decks / show`, deck fingerprints.

### Fixed
- `mtg schedule` wrote the launchd plist but never loaded it.
- Legality came from a card's newest printing, so non-tournament printings (e.g. gold-border
  World Championship decks) made Sylvan Library, Vampiric Tutor, and Blast Zone read "not legal".
  Now merged across all printings.
- MTGO events published before their lists were stored empty and never retried.
- Secret Lair reversible printings counted as separate cards.

## [0.1.0] — 2022

Original scripts: Firestore, Selenium scraping, dict-backed classes. Preserved as a tag.
