# Add a game

A game joins Riffle as a set of files: what the game is made of, where its catalog comes from, the models that turn that source into the shared tables, the formats its lists are checked against, and a capture store its tests build from. No shared table, shared model, or driver code changes for a new game. This page says how to choose a game, then each step in the order it was done for Flesh and Blood, Star Wars: Legion, and Warhammer 40,000, and ends with what those three showed about the shared tables for games of units.

## Choosing a game

A game is scored on five questions, in this order. The first two decide whether the game can be added at all; the last three decide when.

1. **May the data be kept?** Read the publisher's terms, and the terms of the source the catalog would come from. If neither allows a copy to be kept, the game is not added.
2. **May it be republished?** A release is a copy given to others. If the terms allow keeping but not republishing, the game can be built for the owner's own use but its tables are left out of every release, and the source's attribution says so.
3. **Does the owner play it?** A game someone uses is tested by use; one nobody plays is not.
4. **Is there a usable source?** A source is usable when it is complete enough to create the catalog (every card or unit, with what identifies it), it is kept up to date, and it can be read by a program at a stated pace. A source that must be scraped from a page meant for people does not count.
5. **How large is the community?** More players means more lists, more prices, and more people who could use the data. It breaks ties between games that pass the first four.

Write the answers down with their sources before any code is written. Where the terms are not yet read, the game can still be built against synthetic fixtures, with its source held (step 2), so the work is ready when the answer comes.

## Steps

### 1. The game's file

Write `curation/games/<code>.toml`. It names:

- `components`: what the game is made of, such as `card` and `token`, or `unit`, `upgrade`, and `mission`.
- `markets` and `finishes`: where a copy is sold, and each way a copy is finished, as values of their own (Flesh and Blood's are `nonfoil`, `rainbow_foil`, `cold_foil`, and `gold_cold_foil`; a game of miniatures has none).
- `capabilities`: what Riffle does for the game. A model tagged with a capability the file does not declare is refused by name. `rules` builds the game's rules documents from its publisher ([Add a rules document](add-a-rules-document.md)).
- `creating_source`: the one source the game's catalog rows are created from. Every other source matches onto them.
- `[seeds]`: the identifier scheme each kind of row is seeded from. When the game prints its own identity (a card id, a set code), seed from that and not from any source's own id, so a second source gives the same Riffle id. Write each seed form in the file's comment, with an example.
- `[recognition]`, for a game that declares the `recognition` capability: the threshold, margin, and weights a scan is decided by, and whether they were measured.

### 2. The source

A source is `curation/sources/<source>.toml`, a provider in `src/riffle/sources/<source>.py` registered in `PROVIDERS`, and a test file `tests/providers/test_<source>.py`.

- A source that serves a file of rows (a JSON list) needs no code of its own: subclass `Documents` and set its `name`. The tests for that shape are shared in `tests/providers/documents.py`.
- Set `held` in the source's file to the reason no collector may ask it, while its terms are unread or no source is chosen. A held source is refused by `collect` before anything is asked, has no collector job, and is left out of the collect loop's targets. Remove `held` only once the terms are recorded and allow it; then add the source's `collect-<source>` job to `jobs.toml` and its target to `tests/unit/captures/support.py`.
- If the source serves pictures, add a `[options.pictures]` table: the picture hosts, the pace, and the largest picture it may send.
- A source that publishes results with players' names says what Riffle may do with them, in three keys, and names itself in two more:
  - `show_handle`: whether a player's handle may be shown beside their results. It is false when the key is absent, and is set true only for a source that publishes names players chose for themselves and whose terms allow showing them. The private `players` dataset carries it to the service ([its datasheet](../reference/datasheets/players.md)).
  - `profile_url`: the address of a player's profile page on the source, with `{handle}` where the handle goes, such as `https://example.com/players/{handle}`. The service reads that page once to check a code a person who claims the handle has placed there. It must be an `https` address with `{handle}` in it, and is empty or absent where the source has no page a player can edit.
  - `title` and `games`: the source's own name as it writes it, such as `Magic Online`, and the ids of the games its results are of, such as `["mtg"]`, which a person picking the source to claim a handle reads. Both are required where `profile_url` is set, and each game must be one `curation/games/` declares.
  - `win_rates`: whether the metagame's matchup counts, from which win rates and tiers are drawn, may be made from the source's results. It is true when the key is absent. Magic Online's is false: in 2015 Wizards asked a site to take down the matchup win rates it made from Magic Online's results.

### 3. Staging

Under `models/staging/<source>/`, declare one source table for each feed and version of its shape (`<feed>__v<n>`), with each column's type and whether it is required, and one view a feed named `stg_<source>__<feed>__v<n>`. A staging view does no more than type and rename what the feed gives; a view that unnests or joins belongs to the game's models. Add the new files to the list in `tests/build/test_transform.py`.

### 4. The game's models

Under `models/games/<code>/<capability>/`, write a model named `<code>__<table>` for each shared table the game gives rows to, tagged `game:<code>` and `capability:<capability>` in `dbt_project.yml`. The shared model in `models/catalog/<table>.sql` unions every game's, so it is not edited.

- Start from an `int_<code>__days` model: the stamps of the captures, one row each. A game whose catalog is several files reads each file as it stood on each day with `in_force`, since an unchanged file is not captured again.
- Make ids only with `riffle_id(seed)`, and give every id an `external_ids` row (the scheme and the seed value), which the `derives` test requires.
- Normalise a printed name for a seed with `seed_name(name)`, which matches the core's `seed_name`. Pin a few seed values in a test so a change to the normalisation is caught.
- Use `seen` for `first_seen`, `last_seen`, `retired_at`, and `updated_at`, and `runs` for any history.
- A table only the game has follows `mtg_cards` and `mtg_printings`: it is named `<code>_<table>`, is released with its own contract, and starts at schema version 1 if its shape is settled, or 0 if not.
- Write the vocabulary the source's codes stand for (an edition letter, an art variation) as a values table in the game's models, and test that no code in the data is missing from it.

### 5. The seed checks

Before Riffle mints ids for a game, the seeds must be shown to be safe. Each check is a dbt test in `tests/games/<code>/`, tagged with the game and `capability:identity`, under the `seeds_in_doubt` gate, which holds the build:

- no two rows share a seed value they should not (two cards that normalise to the same name and pitch, two printings with the same card id, edition, and art);
- no code in the source is missing from the vocabulary;
- no name holds a character the normalisation treats in doubt (`seed_name_doubtful`), such as ß or a ligature, whose seed could differ between the build and a device.

Write a fixture that triggers each check, so each is seen to fail.

### 6. Formats

Write `curation/formats/<code>/<format>.toml` for each format: its sections and which of them count, the main section's size, the copies allowed, where banned and restricted cards are read from, and, for a game of units, the points limit and the count of each role.

### 7. Fixtures and the store

Write the source's files by hand in `tests/build/<code>.py`, in the source's own shape, over at least two days so changes are seen, and keep the store it captures in `tests/fixtures/captures/<code>/`. `python -m tests.build.<code>` writes it again. Copy no card text or unit rules: a fixture needs only the few names and numbers a test asks about. Put every hard case of the game in it. For Flesh and Blood these were a pitch triplet, the same art in two editions, a card with several art variations, a token, a banned card, and a living legend that changes on the second day.

Then update the counts in `tests/build/test_golden.py` (the rows of `games` and `formats`) and `tests/build/test_transform.py` (the released tables), and write the new tables' contracts with `riffle build contracts`.

### 8. Pictures and recognition

For a game that declares `recognition`:

- `pictures.wanted(printings)` chooses one picture for each piece of art, and `pictures.fetch(wanted, sources)` keeps them in the private cache at each source's pace. The cache is never captured and never released.
- `recognition.index(build_id, game)` makes the game's index for the core from the build's printings and the cache, with the game's numbers and the fingerprint method's name.
- Beside the index, the core writes `printings.json`, which names each printing the index holds by its product id: the item it is a printing of, and its name, set code, collector number, and language. It also gives the fields only some games print: the card id, the edition, the art variation, and the pitch, which Flesh and Blood prints, and the frame, the border, and whether it is a promo, which tell Magic's printings apart. The game names each field it gives under `[recognition.labels]`, as `label = "table.column"` of the catalog, read by the printing's product id or else by its card's item id; a label that is not one of these fields, or names no such column, is refused.
- On reef the orchestrator runs both after each build: the picture fetch asks every source whose definition has an `[options.pictures]` table, and the index of each game with `[recognition]` numbers is kept in its build with its printings, in the folder `recognition.folder(build_id, game)`: `builds/<build>/recognition/<game>/recognition.index` and `printings.json`, the names the apps load an index by, so the folder can be put in an app as it is.

No fingerprint method is proven yet. The build makes two, through the core. `exact-bytes-1`, the default, recognises the cache's own files and nothing else. `card-dct256-1` recognises a photograph of a card: the core makes it from a picture's pixels and the card's four corners, the same on every platform, so one index serves the iPhone, Android, and the web. The build decodes each cached picture and gives the picture's own corners, since the cache holds flat scans of cards alone. A game's index is made by it when the game's `[recognition]` table says `method = "card-dct256-1"`, and the game's `[recognition]` numbers are replaced with ones measured on labelled photographs before any index is released.

### 9. The rules engine

A game the engine plays is a crate of its own, `engine/crates/games/<code>/`, named `riffle-engine-<code>`. The engine knows what card games share (zones, objects, a stack, priority, costs, targets, events, continuous effects), and the crate gives it the rest. `engine/crates/engine/tests/toy.rs` is a whole game in one file, written this way, and is the place to start.

The crate gives three things:

- `RULES`, a `riffle_engine::Rules`: how a game is dealt and started, a turn, the state-based actions, damage, timing, its zones, its resources, and `extension`, which makes the state the game's own rules keep in each game.
  - `zones`, a `riffle_engine::Zones`: each zone the game has by the name a behaviour uses, beside what the game calls it; the zones a player plays cards from by the rules alone, as from a hand; and the zones whose cards only their owner sees. The engine has eight zones of its own (library, hand, battlefield, graveyard, stack, exile, command, and sideboard), and a game lists those it has. Any other name is a zone of the game's own, and each player has one of it: Flesh and Blood declares `pitch` and `arsenal`, and the toy game declares `ashes`. The game's code names such a zone with `riffle_engine::zone!("pitch")`. A behaviour that names a zone its game lacks is refused when a run reads its list, with `run.behaviours_invalid`.
  - `resources`, a `riffle_engine::mana::Resources`: the kinds of mana a player's pool holds, by the letters of the core's mana notation (`W`, `U`, `B`, `R`, `G`, and `C`), and, for a game that pays by giving up a card, the kind that card makes and the zone it goes to. Magic holds all six and gives up nothing; Flesh and Blood holds `C`, its resource points, made by pitching a card to `pitch`; the toy game holds one kind, its ember. A cost is read by the core's mana notation (`riffle_core_math::mana_cost`), so every game writes costs the same way.
- That state, a type of the crate's own that implements `riffle_engine::Extension`, read and changed with `game.extension::<T>()` and `game.extension_mut::<T>()`. Magic's holds its commanders, the lands played this turn, the time of day, and the range of influence; Flesh and Blood's holds the combat chain. The engine reads it only through the trait's methods, each of which a game without such a thing leaves as it is.
- `PLAYED`, a `riffle_engine::Played`: the rules, and what the runner, the bindings, and the website need to know of the game. That is its pilots, the sections of a list it reads beyond the main deck and what it does with each (`Beside`, `Hero`, `Commander`, `Outside`), the goldfish outcomes it can be asked about, its opening hand (`Hand::Dealt(n)` or `Hand::Intellect`), whether it has a mulligan, the learner's `Encoding`, and its formats' deck rules. `Played::of(&RULES)` gives a game played from its rules alone, and a crate changes only what differs.

Then name the game in these places, and nowhere else:

- `Cargo.toml` at the root: the crate in `members` and in `[workspace.dependencies]`.
- `engine/crates/runner/Cargo.toml`: the crate as a dependency.
- `engine/crates/runner/src/run.rs`: `&riffle_engine_<code>::PLAYED` in `GAMES`, the registry. The runner and every binding read the games from it, and `version()` gives each game's code, its pilots, and what it plays (`played`), which is what a page offers.
- `web/src/lib/playtest/types.ts` and `definition.ts`: the playtest page's own list of the games, `played`, and each game's goldfish pilot and outcomes, until the page reads them from `version()`.
- `engine/behaviours/<code>/`: the repository's release of the game's behaviours, written by `engine/scripts/write.py` from the game's tables, and released by `engine/scripts/release.py`, which reads every game with a manifest. A game whose behaviours a parser reads from rules text is listed in `release.py`'s `PARSED`.
- `engine/contracts/observation/<code>.json`, when the game has an encoding: written by `RIFFLE_WRITE_CONTRACT=1 cargo test -p riffle-engine-runner --test observation`.

The game's own tests go in its crate: its scenarios, written from its tables (`riffle_engine::scenario`), its random games and properties (`riffle-engine-testing`), and its goldfish pilot's games.

## Notes on games of units

Star Wars: Legion and Warhammer 40,000 were added to test whether the shared unit tables (`units`, `profiles`, `item_profiles`, `options`, `costs`, `kits`, and `kit_units`) hold a second family of games. **The proof ran on synthetic fixtures written in a shape of our own, not on a publisher's data.** Atomic Mass Games serves no data file for Legion, so the shape is a guess at what a source would give; the Warhammer 40,000 list was written by hand as rows, with no source.

What was shown:

- A Legion list read by `riffle_core.parse_list('swl', …)` and resolved against the catalog is priced from the `costs` and `options` tables alone, and its total matches the total worked by hand under each of two points documents. The same list is checked for its ranks, faction, and options.
- A Warhammer 40,000 list priced from rows of the same tables matches its hand-worked total, including a unit priced by its size and an enhancement priced through the unit that takes it.
- What both games share is in `macros/families/units.sql`: a file as it stood on a day (`in_force`), the editions of the rules a points document names (`rules_editions`), and the history of costs (`costs_history`).

What changed:

- `units` gained one column, `role`: the unit's place in an army where the army rules count units by it (Legion's rank). Nothing else in any of the seven tables changed shape.
- A cost of an option (an upgrade, a piece of wargear, an enhancement) is a `costs` row with `models_min` 0 and no `models_max`. A unit's cost by size uses both.

What the tables do not hold:

- A Warhammer 40,000 detachment, which changes what other choices cost or allow, cannot be written as an `options` row. It needs a table of its own or a rule in the format.
- The core's points limit adds one number for each item, so it cannot price a unit's size or its options. The proof prices lists in the build's tests; the core needs a pricer that reads `costs` and `options` before any list of units is checked on a device.
- The core's list reader does not read a Legion list's per-line points, such as "(+10 Points)"; they are ignored and the price is taken from the tables.

Which tables can move to version 1: all six that are at version 0 held both games without a change of shape except `units`, which gained `role`. They stay at version 0 until they have held a publisher's real data, since a shape proven only on fixtures written to fit it is not yet proven.
