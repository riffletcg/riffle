# Riffle's rules engine

The engine plays card games from data. A card's rules are written in a behaviour language, an interpreter executes them, and a runner plays many seeded games in parallel and reports what happened with an interval on every number.

This folder holds the roadmap rows `stage1`, `proof-behaviour`, `stage2`, `drafting`, `stage3` and `stage4` for Magic and for Flesh and Blood (the rules of each game, a search policy for each, and an interface that plays either game one decision at a time), `forge`, the tooling of `proof-parser`, and the engine's halves of `behaviours` and `playtest`. It plays a large part of Magic's comprehensive rules and of Flesh and Blood's, not all of either: the tables under "Rule coverage" say, rule by rule, what is built and tested, and "What is not built" lists the rest in the order real games need it.

## What is here

| Path | What it is |
| --- | --- |
| `crates/engine` | `riffle-engine`: the state of a game, the behaviour language, the interpreter, priority, the stack, paying costs, a behaviours release in memory, the goldfish setup, the scenario runner, and the environment that plays a game one decision at a time. It knows what card games share and nothing of any one game: each game gives it its rules through `Rules`, a table of hooks, its own state through an `Extension`, and what the runner and the bindings need through `Played`. |
| `crates/engine/src/policy.rs` | The policies that play whole games of any game: `random`, `search`, and `ismcts`, version 1 each. |
| `crates/games/mtg` | `riffle-engine-mtg`: the part of the rules that is Magic's own (how a game starts, the mulligan, the turn, combat, the keywords, state-based actions, the Commander variant and its partners), the goldfish pilot `curve`, its scenarios' setup and steps, and its learner's encoding. It gives them as `RULES`, `PLAYED`, and `ENCODING`. |
| `crates/games/fab` | `riffle-engine-fab`: the part of the rules that is Flesh and Blood's own (how a game starts with each hero's weapons and equipment in their zones, the start, action, and end phases, the combat chain with its queue of attacks, action points and go again, the hero's life and intellect, the arsenal, macros, the keywords, the formats' deck rules), the goldfish pilot `strike`, its scenarios' setup and steps, and its learner's encoding, given as `RULES`, `PLAYED`, and `ENCODING` as Magic's are. |
| `crates/engine/src/environment.rs` | A game of either game played one decision at a time over plain data, `reset` and `step`, for a person's playtest. Beside it, `environment/native.rs` keeps a game in memory for a learner, shaped on PettingZoo's AEC interface, and `environment/encoding.rs` is the observation contract each game's encoding follows. |
| `crates/runner` | `riffle-engine-runner`: experiments, a list's coverage, and the comparison with Forge. Its `GAMES` is the one list of the games the engine plays, which the runner, the bindings, and `version()` read. The library runs an experiment from text; the program `riffle-experiment` runs one from files. |
| `crates/testing` | `riffle-engine-testing`, not published: what the tests share, each game's behaviours release read once, the check of a game's scenarios, and the random games and properties of the property tests. |
| `crates/parser` | `riffle-engine-parser`: writes behaviours from a card's Oracle text, and the program `riffle-parse`, which measures how much of a set it reads. |
| `bindings` | `riffle-engine-bindings`: the engine for every host language, six functions over JSON text. `bindings/generate` builds it to WebAssembly as the npm package `riffle-engine`, and for Swift as `RiffleEngine` and for Kotlin as `uniffi.riffle_engine`; the Python package `riffle-engine` (maturin, `engine/bindings/python`) has the six functions, the learner's environment `riffle_engine.Environment`, and, with the `pettingzoo` extra, `riffle_engine.pettingzoo.RiffleEnv`, a PettingZoo AEC environment. |
| `behaviours/mtg` | A behaviours release's source: 440 hand-written cards, a manifest, and the 405 scenarios that test them. |
| `behaviours/fab` | The same for Flesh and Blood: 64 hand-written cards, the first nine those of the catalog fixture and the rest made up to show a rule, and the 61 scenarios that test them. |
| `scripts` | The tables the cards and scenarios are written from; `write.py`, which writes every file of the release, the catalog fixture, and this README's coverage table from them; and `release.py`, which makes a behaviours release of either game for a published catalog release. No job runs them; run `python3 engine/scripts/write.py` from the repository's root after changing a table. |
| `contracts` | The schemas of a behaviour document, an experiment definition, and an observation contract, each written from the types it describes; each game's observation contract, `observation/mtg.json` and `observation/fab.json`; `problems.json`, every problem code the engine answers with and the values each takes; example experiments with their lists and format documents; the Forge matchups; and the stand-in catalogs the examples and tests read, `fixtures/mtg.json` and `fixtures/fab.json`. |

The engine, the games, the runner, and the parser build for `wasm32-unknown-unknown`, the engine without its native environment, which needs a thread of its own. `bindings` binds them to the browser, Python, Swift, and Kotlin; "Python, Swift, and Kotlin" below says how.

## Running an experiment

```sh
cargo run --release -p riffle-engine-runner -- run engine/contracts/examples/draws.json --out /tmp/draws
cargo run --release -p riffle-engine-runner -- run engine/contracts/examples/fab-draws.json --out /tmp/fab-draws
cargo run --release -p riffle-engine-runner -- run engine/contracts/examples/goldfish.json --out /tmp/goldfish
cargo run --release -p riffle-engine-runner -- run engine/contracts/examples/sealed.json --out /tmp/sealed
cargo run --release -p riffle-engine-runner -- run engine/contracts/examples/draft.json --out /tmp/draft
cargo run --release -p riffle-engine-runner -- run engine/contracts/examples/rochester.json --out /tmp/rochester
cargo run --release -p riffle-engine-runner -- run engine/contracts/examples/winston.json --out /tmp/winston
cargo run --release -p riffle-engine-runner -- run engine/contracts/examples/matchup.json --out /tmp/matchup
cargo run --release -p riffle-engine-runner -- run engine/contracts/examples/commander.json --out /tmp/commander
cargo run --release -p riffle-engine-runner -- run engine/contracts/examples/fab-goldfish.json --out /tmp/fab-goldfish
cargo run --release -p riffle-engine-runner -- run engine/contracts/examples/fab-matchup.json --out /tmp/fab-matchup
```

`--threads <number>` sets the number of threads; the default is every core. The folder named by `--out` must be empty or not there. The program exits with 0 when the run's estimates agree with the exact values, 1 when they do not, and 2 when the run was refused. A refusal is printed as its code and values, such as `run.coverage_below items=[...] required_status="tested"`.

The behaviours folder a definition names is either the repository's, a `manifest.json` with the documents beside it, or a release the platform published, its release manifest with the documents in `behaviours/`. A catalog file may name the release it was read from by `dataset`, `version`, and `manifest_sha256`, as coverage's catalog does; the run then names the catalog so and refuses a release other than the definition's.

An experiment definition (`contracts/experiment.schema.json`, version 0.5.0, which also reads definitions of 0.2.0 to 0.4.0 and ignores the licence those had to give) names a list, the releases to read it with, a seed, a number of games, and one of four kinds of run:

- **`draws`** (`stage1`): shuffle, draw an opening hand, and draw a card a turn, with no game played. For each named group of cards, given as a search expression in the core's search language, it estimates the chance of each count in the opening hand, the chance of at least each count seen by each turn, and, for a mulligan rule over one group, the chance of reaching and of keeping each look.
- **`goldfish`** (`stage2`): one seat plays the deck out for a number of turns against an opponent who does nothing. For each outcome asked about (an amount of damage dealt, a named card cast, a number of lands played) it estimates the share of games in which the outcome had happened by each turn, and the mean turn it first happened on among the games where it did.
- **`draft`** (`drafting`): a pod of seats opens packs from a format's pack recipe and keeps them (`sealed`) or drafts them (`draft`), with no game played. For each named group it estimates the chance that one pack holds exactly each count of the group, and the chance that each seat's pool holds at least each count asked for. A pod may also draft as a Rochester draft (`rochester`) or a Winston draft (`winston`). "Drafting and sealed pools" below says how.
- **`matchup`** (`stage4`, `forge`): two to four decks under the full rules, the list's deck against one opponent's list or more, each seat played by a policy. The decks take turns to go first: in game `i` of `n` decks, the deck at seat `s` is deck `(s + i) mod n`, the list's deck being deck 0, so each deck goes first in every `n`th game and with two decks the list's deck goes first in the even-numbered games. Magic lists that each name their commanders play a Commander game, each commander starting in the command zone and each player at 40 life; "The rules that are played" says which commanders may be partners. `commander.json` is a pod of four decks, every seat choosing at random, one deck led by two partner commanders. It estimates the share of games each deck won, the share drawn or unfinished at the last turn, and the mean number of turns a game lasted. "Policies" below says what the policies do.

Paths in a definition are read from the folder the definition is in.

A definition's `game` is `mtg` or `fab`. Draws, goldfish, and matchup runs play both games; sealed and draft runs are Magic's. A Flesh and Blood list names its hero, weapons, and equipment in sections of their own, and they start the game in the arena rather than in the deck. Its goldfish pilot is `strike`, version 1, which takes no mulligan table, and a lands outcome is refused, since the game has no lands: `run.policy_unknown`, `run.mulligan_unsupported`, and `run.outcome_unsupported` say so, and `run.heroes_invalid` refuses a list without exactly one hero. The example `fab-goldfish.json` dealt 20 damage by turn 8 in all 2,000 games and cast Heavy Blow by turn 8 in 1,470 of them (0.08 s, release build); in `fab-matchup.json`, `search` with 16 playouts a decision won 18 of 24 games against `random`, lost 2, and drew 4 at the 40-turn limit, the games lasting 31.5 turns on average (16 s on 14 threads).

### What a run writes

A run folder holds one run and nothing else.

- `estimates.parquet`: one row for each estimate. The columns are `statistic`, `subject`, `turn`, `count`, `successes`, `value`, `n`, `unit`, `interval_low`, `interval_high`, `method`, `method_version`, `exact_numerator`, `exact_denominator`, `exact_value`, and `within`. The exact value is a fraction in lowest terms, as text, with its nearest double; `within` says whether it lies inside the interval, and is empty where there is no exact value.
- `experiment.json`: what the run was. It holds the definition and its SHA-256, the versions of the engine, the runner, and the generator, each seat with its list's SHA-256 and its policy, the releases read with their digests, the coverage the run had, the statistics convention, the outcome of the exact check, and the tables written with their digests.
- `ro-crate-metadata.json`: the run record, a Process Run Crate in canonical JSON, in the same shape the platform writes for its analyses, under CC BY 4.0, the datasets' licence, which the runner gives every record it writes. A run's id is the SHA-256 of this file, and the platform's reader verifies a folder against it.

### Reproducibility

A run has one seed. Every game draws its random numbers from a stream of its own, found from the seed and the game's number, and the counts of all the threads are added up as whole numbers. The same definition and seed therefore give byte-identical `estimates.parquet` and `experiment.json` on any number of threads. The generator is ChaCha with eight rounds, and a test pins the first values it gives so that a change of library cannot alter results unnoticed. The run record names the number of threads and the times of the run, so it differs from run to run.

## Statistics

Every estimate has an interval at the 95 % level, by the same convention as the platform's analyses and with the same numbers to the last bit: a Wilson score interval for a proportion, and a percentile bootstrap with 2,000 replicates for a mean. A mean of no games is unknown, and a mean of one game has no interval. The bootstrap's replicates are drawn from the engine's generator, one stream to a replicate, where the platform draws them from Python's; the method is the same and the random numbers are not.

### The check against exact values

Wherever a statistic has a closed form, the core's exact value is written beside the estimate. A 95 % interval should miss the true value about one time in twenty, so a few misses among many estimates are expected and many are not. The check counts the estimates whose interval misses the exact value and fails when there are more than chance allows: more than the number that independent intervals, each missing one time in twenty, would exceed one time in a thousand. An exact value of 0 or 1 is not a matter of chance, and the estimate must equal it.

The estimates of one run share their games, so they are not independent, and the bound is a convention and not a proof. Estimates that count nested events ("at least two lands by turn 3", "at least two lands by turn 5") miss together when they miss. Misses that do not grow as games are added are chance: two draws runs of 50 million games each stayed within the bound, with 8 and 2 of 68 estimates outside their intervals and 10 allowed.

What has an exact value:

- Every `draws` statistic.
- In a `goldfish` run, the share of hands kept by each look of the pilot's mulligan table, and, for a pilot that keeps every hand, the share of games with a land played by each turn. The first land drop is where a goldfish game and the draw mathematics overlap. Later land drops do not: a land drawn after a drop was missed is played a turn late, so "three lands played by turn 3" is not "three lands seen by turn 3".

- In a `draft` run, the counts of one pack and of a pool that are a single draw without replacement from one sheet, as "Drafting and sealed pools" says.

No other goldfish or draft estimate has a closed form in the core, and none is checked.

## The goldfish pilot

The pilot is the policy `curve`, version `2`. It is deterministic and draws no random number.

- **Opening hand.** It keeps a hand when the lands in it are within the bounds its table gives for that look, and takes a mulligan otherwise. The table is in the definition, for each look the fewest and the most lands a kept hand holds. Left out, it is the pilot's default: two to five lands for the first look and the second, and one to five for the third. Empty, every hand is kept. A look past the end of the table is kept. `version()` lists each policy's defaults.
- **Letting a card go**, to the bottom of the library after a mulligan or to discard: a land while the hand holds more than four, otherwise the spell with the highest mana value.
- **A turn.** In its own main phases, with nothing on the stack, it plays a land if it can, then casts the spell with the highest mana value it can pay for, and again until nothing can be cast. It pays mana automatically, pays no optional cost, and activates no ability other than the mana abilities that payment taps.
- **Targets.** An opponent if one can be the target, then something an opponent controls, then the first target offered.
- **Combat.** Every creature that can attack does.

Among equals it takes the first.

## Drafting and sealed pools

A `draft` run reads a format document's packs part (its sheets, slots, and weights, in the shape the core's list crate reads) as a recipe, and the run's list as the cube the sheets hold. Each game of the run is one pod.

- **Opening a pack.** A pack is opened slot by slot, in the recipe's order. A slot first chooses one of its sheets, each as likely as its weight, and then draws its cards from that sheet one at a time without putting any back. Every pack of a pod draws from the same sheets, as the cards of a cube are drawn. A voucher is an item that stands for a draw: when one joins a pool it is set aside and a card drawn from the sheet it opens joins in its place.
- **Sealed.** Each seat in turn opens its packs and keeps every card.
- **Draft.** Each round every seat opens a pack. Pick by pick, each seat takes one card from the pack it holds, and the packs move one seat on, to the left in the first round and every second round after it and to the right in the others. The last card of a pack is taken without asking.
- **Rochester draft.** Each round the seats in turn open a pack face up, and the table takes from it one card at a time, round from the seat that opened it and back.
- **Winston draft.** Every pack makes one stack, from which three piles are dealt; in turn each seat takes a pile or leaves it, a card from the stack added, for the next.
- **Picks.** A pick is a decision put to the seat's policy through the same `Chooser` seam a game's decisions go through. A seat is shown only its own pool and the pack in its hand. Three policies exist, version 1 each: `random`, which picks uniformly from a random stream of its own so the cards dealt do not depend on how seats pick, and takes a Winston pile one time in two; `first-of-groups`, which takes the first card of the first group, in a stated order of preference, that the pack holds, and otherwise the pack's first card; and `ratings`, which takes the card rated highest by the ratings it is given, item by item, and is refused with `draft.ratings_missing` without them. In a Winston draft the last two take a pile that holds a card they want.

The results follow the statistics convention above. A count has an exact value when it is one draw without replacement of a fixed number of cards from one sheet, which the core gives as a hypergeometric probability: a pack when no slot chooses between sheets and at most one of the sheets it draws from mixes the group with other cards; a sealed pool under the same condition with no vouchers; and a drafted pool, Rochester's too, when every seat picks at random from one sheet with no vouchers, since seats that pick without looking deal the cards out evenly. A Winston pool has none, since a seat holds as many cards as the piles it took. A seat that picks by what the cards are takes cards out of the packs the others see, so no pool in that pod has an exact value. A slot that chooses between sheets, a group drawn from two sheets, or a voucher gives a mixture or a sum of draws that the core has no function for, and is not checked.

Packs opened each from a fresh set of full sheets with weights on single items, as a printed product's are, are not built.

## Policies

A seat in a `matchup` or a playtest is played by a policy, by name and version. The policies are the engine's, not a game's: a game says through `Rules` where a copy of its game can be played on from, and how. Each draws its random numbers from a stream of its own for each decision, found from the run's seed, its seat, and how many decisions it has made, so a game played straight through and the same game replayed from its log of choices play alike.

- **`random`**, version 1: any option, each equally likely.
- **`search`**, version 1: each option is tried in many games that fit what the seat sees, played out at random, and the option that wins most is taken. A game that fits what the seat sees is the game with every card the seat cannot see dealt again at random, so the search reads nothing hidden. A game can be played on from a copy only where a seat was asked at priority, so the search keeps the last such copy and the seat's answers since, and each playout gives those answers again before it tries an option. The budget is a number of playouts for each decision, never a time, spent by sequential halving (Karnin, Koren, and Somekh, "Almost Optimal Exploration in Multi-Armed Bandits", 2013): each round every option still in play gets an equal share and the half that won less goes out. A win counts 2, a draw or an unfinished game 1, and a loss 0, so every build chooses alike. A decision before the first priority, such as a mulligan, takes the first option.
- **`ismcts`**, version 1: information set Monte Carlo tree search (Cowling, Powley, and Whitehouse, "Information Set Monte Carlo Tree Search", 2012), with sequential halving at the root (Pepels, Cazenave, Winands, and Lanctot, 2014). Each playout tries an option from a sample of the root, as `search` does; where `search` then plays on at random, `ismcts` goes down one tree of the decisions that follow, every seat's, shared by all the playouts, and each seat chooses the answer with the highest upper confidence bound for it (UCB1). An option that needs further answers to be good, such as a spell and then its target, is so valued by the answers the tree finds for it. The budget is a number of playouts, as `search`'s is, so the two compare at equal cost.

With 8 playouts a decision, `search` won 22 of 24 games of the red-green example against a seat that chose at random (95 % interval 0.74 to 0.98), and with 32 it won all 40 games of `contracts/examples/matchup.json` (104 s on 14 threads, release build). A game asks about 110 decisions at priority, and a playout takes about 8 ms, so a run of `search` against `search` costs minutes for each hundred games.

`ismcts` is tested against `search` in three mirror matches of the example lists at equal playouts: on 7 December 2026, at 40 games each and 32 playouts a decision, it won 42 of 120 games and `search` 38, with 40 drawn, a small edge within chance at that many games. The weekly run plays 334 games at 128 playouts.

In Flesh and Blood, with 16 playouts a decision each played out for up to 60 turns, `search` won 20 of 24 games against a seat that chose at random, both playing a 40-card deck for a hero with 20 life (21.5 s, release build). With heroes of 40 life most random playouts do not finish in 60 turns, and the search learns little from them.

## Playing one decision at a time

`crates/engine/src/environment.rs` plays a game of either game one decision at a time over plain data. The state of a game in progress is the seed, the table it was set up with (the game, `mtg` unless said; each seat's deck and sideboard by item, together at most `DECK_LIMIT` (500) cards; the behaviours, the turns, and who plays each seat: a person or a policy with its parameters), and the index of every option chosen so far: its log of choices. `reset(seed, table)` deals a game and plays it until a person must decide; `step(state, action)` gives that person's answer and plays on until a person must decide again or the game ends. Each replays the log from the start, which the engine's determinism makes exact, so the state is small, can be saved or sent anywhere, and holds nothing a seat may not see but the seed. What each returns is the new state, the decision put to the person with its options named, the game as that person's seat sees it, the turn, whether the game is over, its winner, and the log. A wrong answer is refused with a code: `engine.state_invalid`, `engine.setup_invalid`, `engine.behaviour_invalid`, `engine.no_behaviour`, `engine.action_invalid`, or `engine.game_over`.

The game as a seat sees it, the view, is `{seat, turn, active, step, players, zones}`. Each player is `{life, zones, revealed, actions}`: their life, their own zones, the cards of their hidden zones that have been revealed, and their action points in a game that counts them. Each zone, a player's or one the players share, such as the battlefield, the stack, exile, and the command zone, is `{zone, called, count, cards}`: its name in a behaviour, what the game calls it, how many cards it holds, and, where the seat can see into it, its cards in order. A seat sees into every zone but a library and another player's hidden zones; a seat that controls another player's turn sees that player's hand.

`environment/native.rs` keeps the game in memory instead, for a learner: a step costs the play from one decision to the next rather than a replay. It is shaped on PettingZoo's AEC interface (`reset`, `agent_selection`, `observe`, `step`, and `last`, with each seat's rewards) and plays the game on a thread of its own, so it is not built for WebAssembly. A seat observes the game as four tables of whole numbers and a mask of the options it may choose, by its game's encoding; `contracts/observation/mtg.json` and `contracts/observation/fab.json` are those contracts, and `contracts/observation/observation.schema.json` their schema. `RIFFLE_WRITE_CONTRACT=1 cargo test -p riffle-engine-runner --test observation` writes them again after a change to an encoding.

## The bindings

`bindings` exports six functions, each taking and giving JSON text. An answer that could not be given has a `problems` list holding each problem as a stable code and the values its message takes, for the page to word in its own language; any other answer has an empty `problems` list.

| Function | What it gives |
| --- | --- |
| `version()` | The versions of the engine, the runner, the behaviour language, the generator, the environment, and the experiment schema; every policy with its version, parameters, and defaults; the policies that can play a seat of each game; the games it plays, the first of them the one a setup that names none plays; and, for each game, what it plays: the sections of a list beyond the main deck, each with its role and, for commanders, the most a deck may have; the outcomes a goldfish game can be asked about; the opening hand; whether it has a mulligan; and what it calls each zone. |
| `coverage(list, catalog_release, behaviours_manifest)` | For each line of the list, its item in the catalog release and its behaviour's status in the manifest, the lowest status, and whether the list can be played. The behaviours are the engine's manifest, or a release as `run` takes one with the documents of the list's items, either game's as the manifest names it. A release built from another catalog release is refused with `engine.release_mismatch`. |
| `run(definition, inputs)` | The same run the native runner makes, from the definition and its inputs (the list, the catalog, the behaviours, and an opponent's list), as the rows and `experiment.json`'s content. The catalog names its release as coverage does, by `dataset`, `version`, and `manifest_sha256` beside its names, products, and rows, and the run names it so; a catalog that names none is known by its text's SHA-256. The behaviours are a published release, as `release` (the platform's release manifest) and `documents` keyed by their paths, `behaviours/<item>.json`, holding any of its items; or the repository's, as `manifest` and `documents`. A refusal is `engine.definition_invalid` or `engine.run_refused`, whose `reason` is the problem that refused it, a code such as `definition.games_invalid` or `run.coverage_below` with its values. |
| `reset(seed, setup)` and `step(state, action)` | A game one decision at a time, as above. A setup's `game` names the game, Magic's unless said; a state carries its game. |
| `record(state, context)` | The record of a game played one decision at a time: the files of its run folder, `game.json`, `choices.json`, and the run record, and the run's id. The context names the game, names the catalog and behaviours releases it was played with, and says when it was played; the record carries the runner's licence, CC BY 4.0. |

`bindings/generate` builds the package into `bindings/wasm/pkg` (about 2 MB of WebAssembly). The goldfish and draws examples give answers byte-identical to the native build's: `bindings/tests/golden.json` holds their SHA-256, the Rust test `bindings` checks the native build against it, and `node --test bindings/wasm/tests/` checks the WebAssembly build. Every code a function can answer with is listed, with its values, in `contracts/problems.json`.

### Python, Swift, and Kotlin

| Language | Package | Built with |
| --- | --- | --- |
| Python | `riffle-engine`, imported as `riffle_engine` | PyO3 and maturin, from `bindings/python` |
| Swift | `RiffleEngine` | UniFFI, as an XCFramework for a Mac, an iPhone, and the simulator |
| Kotlin | `uniffi.riffle_engine` | UniFFI; tested on the JVM |

Each has the same six functions over the same JSON text, named in its language's style, such as Swift's `reset(seed:setup:)`; a step's `action` is a `UInt32` in Swift and a `UInt` in Kotlin. Python alone has the learner's environment, `riffle_engine.Environment`, and, with the `pettingzoo` extra, `riffle_engine.pettingzoo.RiffleEnv`. Every language's tests read `bindings/tests/cases.json` and `bindings/tests/golden.json`, so each gives the native build's answers:

```sh
uv run --locked --project engine/bindings/python --extra pettingzoo pytest engine/bindings/python/tests
engine/bindings/generate swift && (cd engine/bindings/swift && swift test)
engine/bindings/generate kotlin && android/gradlew -p engine/bindings/kotlin test
```

## The comparison with Forge

Forge, the open-source Magic program, is a second opinion on the rules: the same two decks are played many times by Forge's computer players and by the engine's, and a difference in the share of games a deck wins that chance does not explain is a finding, to be traced to a card or a rule. `contracts/forge` holds three fixed matchups of the example lists, each `search` against `search` over 200 games. Nothing of Forge is linked into the engine:

```sh
cargo run --release -p riffle-engine-runner -- forge-decks engine/contracts/forge/red-green-v-mono-red.json --out /tmp/forge-decks
cargo run --release -p riffle-engine-runner -- forge engine/contracts/forge/red-green-v-mono-red.json --log forge.log --out /tmp/riffle-matchup
```

`forge-decks` writes the two lists as Forge deck files, the list's first. Forge plays them in its simulation mode (`forge.sh sim -d <deck> <deck> -n 200`), with its output kept in `forge.log`. `forge` then makes the engine's run of the same matchup into the folder named by `--out`, counts the result lines of Forge's output, and compares the share of games the list's deck won in each by Newcombe's hybrid score interval for a difference of proportions (method 10 of "Interval estimation for the difference between independent proportions", Statistics in Medicine, 1998). It exits with 0 when the interval holds no difference, 1 when it is a finding, and 2 when it was refused. The form of Forge's result lines is Forge's own and may change with its version: a log with no result line is refused rather than read as no games.

## The parser

`riffle-engine-parser` reads a card's Oracle text line by line into a behaviour document with the source `parsed` and the status `written`, and gives no behaviour at all when it cannot read every line, naming the lines it could not. It reads keywords, spells that draw, gain or lose life, scry, surveil, destroy, exile, tap, untap, counter a spell, create tokens, deal damage, return to hand, pump, and put counters; triggered abilities on entering, attacking, dying, upkeep, and casting an instant or sorcery; activated abilities with a tap or mana cost; and mana abilities. It refuses cards of more than one face and type lines it does not know. It writes the hand-written behaviour of every card in its test set exactly, and reads the wordings before and after Bloomburrow's change from "enters the battlefield" to "enters" alike.

`riffle-parse measure <cards.json> <behaviours folder> [--json report.json]` reads cards in Scryfall's form and prints, for each set by release date, how many cards are written, how many execute (the interpreter accepts the behaviour and four random games with the card in both decks end within their bounds with every card in one zone), and how many are tested (every scenario that names the card passes with the parsed behaviour in place of the hand-written one), how many cards with a hand-written behaviour it cannot read, how the cards reworded at Bloomburrow read both ways, and the lines it most often cannot read. On the 28 cards in the platform's catalog test captures it wrote 14, all 14 executed, and 8 were tested; the lines it could not read were cards of more than one face (9), token and emblem type lines (3), Black Lotus's mana ability (2), and an emblem's trigger (1). It has not been run on a whole set.

## Releasing behaviours

A behaviours release names the catalog release it was built from, the build that made it, and the status of every item. `behaviours/mtg/manifest.json` is the source's manifest: its `items` must equal the documents' statuses, or the release is refused. A committed file cannot name the commit it is in or the image a build ran in, so the source leaves `build_id`, `created`, and `environment` out, and `scripts/release.py` writes the release:

```sh
uv run python engine/scripts/release.py <catalog release folder> <out>
uv run python engine/scripts/release.py --game fab <catalog release folder> <out>
```

It maps each document to the catalog release's item by name, and a Flesh and Blood document by name and pitch, since the cards of a pitch triplet share a name, and writes the documents and a manifest with the build's id (its UTC time and commit), its time, its environment in the platform's shape, `built_from` naming the catalog release with the SHA-256 of its manifest, and every item's status, in the form the platform's release step publishes. Run it inside the build image, as the release step requires; outside it, it refuses. `scripts/test_release.py` builds a catalog release, makes a behaviours release for it, has the platform's release step publish it, and checks the manifest against `contracts/release-manifest.schema.json`.

## The rules that are played

Magic's rules are played as the comprehensive rules give them, as far as the coverage table below says. In short:

- **The game and the turn.** Two to four players, free-for-all with attacks on several players, the limited range of influence option for what is targeted, attacked, and affected, and the Commander variant. A Commander deck has one commander or two partners: partner, partner with its named card, a partner keyword with its text (partner—friends forever), choose a Background, and Doctor's companion, which never combine; `run.commanders_invalid` refuses any other pair. Partner with's search trigger is not built. Mulligans by the current rule, every step and phase with its turn-based actions, priority, the stack, one land a turn, a mana pool that empties between steps, cleanup with discarding and a second cleanup step when something happens in the first, and a player leaving a game that goes on, what was attacking them leaving combat.
- **Casting and costs.** X, hybrid, monocoloured hybrid, Phyrexian, and snow mana; every kind of cost the language has (tapping and untapping, sacrificing, paying life, discarding, exiling, tapping other permanents, returning a permanent, removing and putting counters, loyalty); additional and alternative costs; casting a card without paying its mana cost, or for an alternative cost, as an effect resolves, from whatever zone it is in, which cascade, discover, madness, and suspend use; increases and reductions; and the total cost locked in before mana abilities are activated to pay it. Mana that a triggered mana ability would add as a permanent is tapped for mana counts towards what can be paid, whatever kind and amount it adds. Convoke, improvise, and delve pay part of a spell's cost by tapping creatures or artifacts and exiling cards from the graveyard, in the check of what can be cast and in the payment, and pay generic mana or, for convoke, mana of a creature's colour, never a {C} symbol; the mana spent on a spell is recorded by colour, which sunburst and converge count. A cost that cannot be paid makes the action unavailable.
- **Special actions and casting later.** Turning a face-down permanent face up, foretelling, plotting, suspending a card, and putting a revealed companion into the hand are special actions that do not use the stack. A player may reveal a companion from the sideboard, a zone outside the game, before the game begins when every card of the starting deck meets its condition. A split card with fuse may be cast from the hand as both halves. Replicate is an additional cost paid any number of times, each payment a copy. A card exiled by foretell or plot carries leave to be cast from exile for the named cost from the next turn on, as sorceries for plot; a suspended card loses a time counter at each of its owner's upkeeps and may be cast without paying its mana cost when the last is removed, and has haste until its owner first loses control of it; a card discarded with madness is exiled and may be cast for its madness cost as the madness ability resolves.
- **Face-down spells and permanents.** Morph, megamorph, and disguise cast a card face down for {3}; manifest and cloak put the top card of a library onto the battlefield face down, and manifest dread one of the top two, the other going to the graveyard. A face-down spell or permanent is a nameless 2/2 creature with no other characteristics, ward {2} when cloaked or disguised, its copiable values are those, and it is hidden from every seat but its controller's and owner's, as a sample deals it again. It is turned face up for its morph or disguise cost, with a +1/+1 counter for megamorph, or, manifested or cloaked, for its mana cost when it is a creature card.
- **Abilities and effects.** Triggered abilities in the order the active player's go first and each player orders their own, delayed and mana triggers, triggered abilities that work from exile, the command zone, or a graveyard where they say so, emblems, the monarch (passed to the active player, or the next, when the monarch leaves the game), the initiative and the four dungeons (Lost Mine of Phandelver, Tomb of Annihilation, and Dungeon of the Mad Mage, which a player ventures into, and Undercity, which the initiative brings), whose venture marker moves room by room until the dungeon is completed, flipping a coin, naming a card, ending the turn, day and night, goad, linked abilities kept apart by name, modal spells, continuous effects in layers with timestamps and dependency, text-changing effects, copies with exceptions, replacement and prevention effects over damage, tokens, zone moves (entering included), draws, life gain, counters (the counters a permanent enters with for its printed loyalty, defense, or first lore counter among them), destruction, untapping, and steps, with the affected player choosing their order after a spell's or ability's own replacement of its effects, each applied once to an event.
- **Combat.** Attacking players, planeswalkers, and battles, goaded creatures attacking as they must, blockers, several blockers with the damage divided as the attacker's controller chooses, a first-strike damage step, and the combat keywords.
- **State-based actions.** Every one of 704.5 and 704.6 that concerns a built rule, all performed at once and checked again until none applies, and never while a spell is resolving.
- **Card types.** Planeswalkers and loyalty, battles and their protectors, a Siege staying while its ability for its last defense counter waits and then cast transformed, Classes and their levels, meld pairs, daybound and nightbound cards, Sagas, Auras (cast and put onto the battlefield), Equipment, Fortifications, transforming and modal double-faced cards, flip, split, adventurer, and leveler cards, tokens, and copies of spells.
- **Keywords.** The 180 keyword actions and abilities the coverage table marks built, each either read by the Magic crate where it matters or written out as abilities in the language.

Flesh and Blood's rules are played as its comprehensive rules give them, as far as its coverage table says, for two to four players:

- **The game and the turn.** Each hero starts in the arena with its weapons and equipment, at most one equipment in each of the head, chest, arms, and legs zones and two weapon zones' worth of weapons, a two-handed weapon filling both; what does not fit stays out of the game, each player's life is the hero's, and each player draws up to the hero's intellect. A turn is a start phase in which what triggers resolves with no player getting priority, an action phase, and an end phase: the turn-player may put a card from hand into an empty arsenal, each player puts the cards they pitched on the bottom of their deck in the order they choose, the turn-player's permanents untap, action and resource points are lost, and the turn-player draws up to intellect (every player on the first turn). A macro is an object in the arena that is no card and that no player owns, under the control a format's rules give it; once it leaves the arena it is gone (1.5).
- **Playing cards.** The turn-player has one action point in the action phase; an action card or an action ability costs one. A cost is paid with resource points, and a card is pitched from hand for its pitch value only while what the player has cannot pay; a card cannot be pitched to pay for itself. Go again gives an action point as the card resolves, or as an attack's Resolution Step begins. Instants are played at any priority, and so is an attack that may be played as an instant, for no action point; attack reactions are played by the attacking player and defense reactions by the defending player in the Reaction Step. Cards in the arsenal are played as from hand. An effect that pitches cards has its player choose them from hand and gain the resource points they are worth, all of them or, with too few in hand, none (8.5.44).
- **Properties.** A card's colour is its colour strip, red, yellow, or blue for a card printed with a pitch of 1, 2, or 3, and none for one printed with no pitch (2.1); an effect may read it, and a card's traits, which add no rules of their own (2.13).
- **Effects together.** Continuous effects apply in Magic's layers, whose order is that of Flesh and Blood's stages and substages wherever a card the engine plays could tell them apart: an effect that sets power applies before one that adds to it, whatever their timestamps (6.3.3). An effect that says a property can't be added applies before every effect that would add it, and leaves the property an object has apart from such effects (6.3.1, 6.3.7); an effect that takes abilities away takes none another effect gave (6.3.6). Replacement effects apply a kind at a time: a spell's or ability's own and those that say how an object enters, then standard-replacement effects, then prevention effects; within a kind, each player applies theirs in turn from a player the turn-player selects once for the event, ordering their own (6.5).
- **The combat chain.** An attack resolves onto the chain, and the Layer, Attack, Defend, Reaction, Damage, and Resolution Steps follow, the chain closing when no further attack is made. An attack played while the chain is open waits in a queue in the arena and becomes the next chain link's attack once the current link resolves. With more than one opponent, the attacking player chooses the hero it attacks. The defending player defends with cards from hand and equipment; dominate allows one card from hand, and overpower one action card. A card defends for its defense as modified, by a counter or an effect. Damage is the attack's power less the total defense, dealt to the defending hero, and piercing adds power when equipment defends. Intimidate banishes a random card of the defending hero's hand face down until the end phase; combo gives its bonus when the named attack was the chain's last; arcane barrier lets a player pay resource points to prevent arcane damage. A weapon attacks through its once-a-turn action ability. When the chain closes, battleworn and temper put a -1 defense counter on the equipment that defended, temper and blade break destroy it, temper only once it has no defense left, equipment stays in the arena, and every other card goes to its owner's graveyard.
- **Counters.** A counter such as "+1 power" or "-1 defense" changes the property it names.
- **Ending the game.** A player whose hero has no life, or who has no hero, loses; when every player would, the game is a draw. With three or four players, the game goes on among the rest.
- **Decks.** `crates/games/fab/src/deck.rs` checks a deck against Classic Constructed, Blitz, Commoner, and Living Legend as the documents in `curation/formats/fab/` state them: the hero's age, the deck's size, weapons and equipment beside the deck rather than in it, cards of the hero's classes and talents or generic, a card with a hero's specialization or hero-metatype only for a hero of that moniker (the moniker's words, whole and in order, in the name before any comma), no macro, both sides of a split-card counted for its supertypes, a generic card having none, and copies by name and pitch, one of a legendary card. Classic Constructed and Blitz retire Living Legends, each on its own leaderboard, by the points in `curation/living_legend/fab.toml`: an adult hero with 1,000 points or more is refused in Classic Constructed, and a young hero with 500 or more in Blitz, with `fab.hero_living_legend`; the signature weapons the file names for a retired hero are refused there too, under any hero, with `fab.signature_weapon`. Commoner retires no one, and the Living Legend format takes every adult hero, a Living Legend or not, and no young one. The table is read as the engine is built. Banned and restricted lists are the catalog's.

The engine's names are Magic's where the two games share a thing: the deck is the library, the arena the battlefield, the banished zone exile, and resource points colourless mana. A Flesh and Blood goldfish game is the pilot `strike`, version 1, against a hero that does nothing: at its own priority it plays the card or ability that scores best (go again first, then an attack, then power), pitches the card worth most, targets an opponent, and puts its strongest card into the arsenal. Over 2,000 games of a 40-card deck for Aria it dealt 41 damage a game in 8 turns on average, and dealt 40 by turn 8 in 1,847.

Where the rules leave a game unable to end (a loop no player can stop), the engine bounds it: a player acts at most `ACTION_LIMIT` times in a step, at most `RESOLUTION_LIMIT` objects resolve with no player acting, and X is at most `X_LIMIT`. A game that reaches a bound is a draw. An action that proves illegal is undone and counts as a pass.

## The behaviour language

A behaviour is the values an item is printed with and a list of abilities. An ability is a tree: what it costs, what it targets, when it triggers, and what it does, each part written with the same few selectors, filters, and amounts. The types in `crates/engine/src/language/` are the grammar, and `contracts/behaviours/behaviour.schema.json` is written from them for other languages. The language is at version 0.5.0, and a document of the same major version up to it reads. In 0.4.0 a zone became a name: a behaviour names a zone by its name, a game declares the zones it has (`Rules.zones`: those of the engine's eight it has, with what it calls each, and its own, such as pitch and arsenal) and its resources, and a run refuses a list with a behaviour that names a zone its game lacks (`run.behaviours_invalid`). 0.5.0 added the hardest cards' primitives: controlling another player's turn, restarting the game, returning a card and attaching it, naming a card, a chosen colour, a life total that can't change, casting from a library while searching it, and an object chosen without targeting by the player a selector names. Every change added a type, a variant, or an optional field, so every earlier document reads the same once its version is raised, and `scripts/write.py` rewrote the repository's.

A cost is written in the core's mana notation and read by `riffle_core_math::mana_cost`: in braces or the short form, in either case, with hybrids of two or three parts (`{W/U/P}`), `{2/W}`, and `{n/X}`. `{W/W}` and a generic part above 1,000,000 are refused.

A behaviour document carries the behaviour, where it came from (`parsed`, `hand-written`, or `needs_engine_change`), and how far it is trusted: `written`, `executes`, or `tested`. A run refuses a list with an item that has no behaviour. It also refuses a list with an item below the status the definition asks for, `tested` unless said, unless the definition allows a partial run, and a partial run names those items in its result. A behaviours release names the catalog release it was built from, and a run refuses the pair when they do not match. A run also refuses a release whose manifest's statuses are not its documents'.

Card names and types are in the documents because the tests need them. No rules text is. The engine's words, such as types, colours, keywords, and counters, come only from behaviours and rules text and are interned; names people give stay strings.

### The scenarios

`behaviours/fab/scenarios` holds 61 Flesh and Blood scenarios, written from `scripts/fab.py` and run by `cargo test -p riffle-engine-fab --test scenarios`; each cites the numbers of the comprehensive rules it shows, and a scenario may check a deck against a format's deck rules as well as play a game. `behaviours/mtg/scenarios` holds 405 scenarios, written from eleven tables in `scripts/`: `proof` (17, the first proof of the language), `language` (63, costs and the parts of the language the proof could not express), `combat` (56, combat, state-based actions, and turn-based actions), `permanents` (43, card types and zones), `keywords` (86), `later` (35, the keyword actions and abilities of the later sets, among them unearth, escape, and the Equipment that make a creature to carry them), `multiplayer` (14, games of three and four, the range of influence, goad, the monarch, and the initiative), `casting` (20, casting from exile and at other times, from the sideboard, and fused, face-down cards, and paying with other things), `basics` (17), `primitives` (35, revealing, exchanging, ending the turn, voting, phasing, provoke, epic, splice, haunt, banding, and the keyword actions and abilities built on them), and `hardest` (19, real cards whose rules are among the hardest to play right). Each sets up a game, takes steps, and states the game it expects, with the numbers of the rules it shows; where a rule is easy to get subtly wrong, the scenario is written so that the wrong reading fails. Magic's steps include passing and restarting the game, and its expectations the active player, the player deciding, each hand, and a permanent's chosen colours.

The engine runs every game's scenarios (`riffle_engine::scenario`): a game gives `Script` its `Setup` and `Step` types, and the engine reads the header, runs the steps, checks the state after each, and words every difference the same way. `cargo test -p riffle-engine-<game> --test scenarios -- --nocapture` prints a line for each scenario.

A behaviour is marked `tested` exactly when a scenario that exists uses it, and a test fails if the two disagree.

### Properties over random games

The properties live in `crates/testing`, and each game's `tests/properties.rs` gives only a `Games` set-up: how a table's game is set up, whether it has Commander games, what a random player leans to, the games each property plays, the turns, and the least life its rules allow. Magic's plays whole games of two, three, and four players, half of them Commander games, with decks drawn at random from every behaviour in the release and every choice made at random among the options the engine offers, 56 games of up to 6 turns a player. `PROPTEST_CASES` sets the number of games. A game is dealt from `Stream::game(seed, 0)`, its decks from `Stream::picks(seed, 0, seat)`, its choices from `Stream::seating(seed, 0)`, and a seat's hidden cards dealt again from `Stream::decision`. At every decision the watcher runs `Game::check`, which in a debug build also compares the characteristics kept with those worked out afresh. Each property is a test:

- `zones_conserve_cards`: at every decision every card is in exactly one zone, or out of the game with the player who owned it, no token, copy of a spell, or ability is counted as a card, and what is left of the stack keeps its order.
- `a_seeded_game_replays_identically`: the same seed and decks give the same decisions, options, choices, history, and final state.
- `every_game_ends_within_its_bounds`: no game panics, every game ends within 50,000 decisions, and a game that ends is won or drawn, with a draw recorded exactly when the game is drawn. The longest of 2,000 games took 258 decisions.
- `a_seat_sees_only_what_it_may`: at every decision the deciding seat's view is the same as in a copy of the game with the cards it cannot see dealt again.
- `different_seeds_give_different_games`: two seeds give two different games.

`crates/games/fab/tests/properties.rs` checks the same properties over Flesh and Blood games of two to four players with random heroes, weapons, equipment, and 40-card decks from the release, the hidden cards being the other players' hands and arsenals and the order of each deck, 48 games of up to 12 turns a player, the turn bound counting every player's turns, and also that no hero's life is below zero.

## Rule coverage

This table is written by `scripts/write.py` from the rule numbers the scenarios cite, so it changes only when the scenarios do. It lists the sections of the comprehensive rules (effective 6 November 2026) that the engine is concerned with and every keyword action and keyword ability of 701 and 702 up to 702.80, with the later ones most often printed. A rule is **built and tested** when a passing scenario cites it or one of its subrules; the last column gives the numbers cited, and the mark does not claim every subrule. A rule is **built, untested** when the engine has it and no scenario cites it, and **not built** otherwise. Rules about play outside a game (deck construction, tournaments) and the casual variants other than free-for-all and Commander are left out. After Magic's tables, a table written from `scripts/hardest.py` lists real cards whose rules are among the hardest to play right, each hard interaction with the scenarios that check it or the engine primitive it waits on.

<!-- coverage: start -->
Of 394 rules: 283 built and tested; 0 built, untested; 111 not built.

#### 1. Game concepts

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 100 | General | not built |  | A section's opening rule, which only says what the section holds; its subrules are cited where built. |
| 101 | Golden rules | built and tested | 3 | 101.4 |
| 102 | Players | built and tested | 1 | 102 |
| 103 | Starting the game | built and tested | 4 | 103.2b, 103.8, 103.8a |
| 104 | Ending the game | built and tested | 6 | 104.2a, 104.3, 104.3d, 104.4a, 104.4b |
| 105 | Colours | built and tested | 3 | 105.2, 105.2c, 105.3 |
| 106 | Mana | built and tested | 1 | 106.3 |
| 107 | Numbers and symbols | built and tested | 10 | 107.3, 107.3m, 107.4c, 107.4e, 107.4f, 107.4h, 107.6 |
| 108 | Cards | built and tested | 1 | 108.3 |
| 109 | Objects | built and tested | 1 | 109.4 |
| 110 | Permanents | built and tested | 1 | 110.5 |
| 111 | Tokens | built and tested | 10 | 111, 111.1, 111.10 |
| 112 | Spells | built and tested | 1 | 112.2 |
| 113 | Abilities | built and tested | 4 | 113.7a |
| 114 | Emblems | built and tested | 1 | 114.1, 114.2, 114.4 |
| 115 | Targets | built and tested | 4 | 115.1 |
| 116 | Special actions | built and tested | 6 | 116.2a, 116.2b, 116.2f, 116.2g, 116.2h, 116.2k |
| 117 | Timing and priority | built and tested | 2 | 117.1a |
| 118 | Costs | built and tested | 22 | 118.3, 118.7, 118.8, 118.9, 118.9c, 118.9d |
| 119 | Life | built and tested | 3 | 119.4, 119.7, 119.8 |
| 120 | Damage | built and tested | 8 | 120.3, 120.3c |
| 121 | Drawing a card | built and tested | 2 | 121, 121.1 |
| 122 | Counters | built and tested | 4 | 122.3, 122.6 |
| 123 | Stickers | not built |  | Needs an attraction deck or sticker sheets, which the runner does not deal. |

#### 2. Parts of a card

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 200 | General | not built |  | A section's opening rule, which only says what the section holds; its subrules are cited where built. |
| 201 | Name | built and tested | 2 | 201.2a, 201.3 |
| 202 | Mana cost and colour | built and tested | 4 | 202.2, 202.3, 202.3e, 202.3f |
| 203 | Illustration | not built |  | A part of the printed card that plays no part in a game. |
| 204 | Colour indicator | not built |  | A card's colours are the behaviour's colours field, so a colour indicator has nothing of its own to build. |
| 205 | Type line | built and tested | 2 | 205.2b, 205.3a, 205.3m |
| 206 | Expansion symbol | not built |  | A part of the printed card that plays no part in a game. |
| 207 | Text box | not built |  | The behaviour language stands for the text box; no scenario reads the printed text itself. |
| 208 | Power and toughness | built and tested | 1 | 208.2a |
| 209 | Loyalty | built and tested | 1 | 209 |
| 210 | Defense | built and tested | 1 | 210 |
| 213 | Information below the text box | not built |  | A part of the printed card that plays no part in a game. |

#### 3. Card types

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 300 | General | not built |  | A section's opening rule, which only says what the section holds; its subrules are cited where built. |
| 301 | Artifacts | built and tested | 9 | 301, 301.5, 301.5c, 301.6 |
| 302 | Creatures | built and tested | 4 | 302.6 |
| 303 | Enchantments | built and tested | 11 | 303.4a, 303.4b, 303.4c, 303.4e, 303.4f, 303.4g |
| 304 | Instants | built and tested | 1 | 304.4 |
| 305 | Lands | built and tested | 4 | 305.1, 305.2, 305.7 |
| 306 | Planeswalkers | built and tested | 5 | 306, 306.5b |
| 307 | Sorceries | built and tested | 2 | 307.1, 307.4 |
| 308 | Kindreds | built and tested | 1 | 308.1, 308.2 |
| 309 | Dungeons | built and tested | 2 | 309.2a, 309.3, 309.4a, 309.4c, 309.5a, 309.6, 309.7 |
| 310 | Battles | built and tested | 5 | 310, 310.12b, 310.7 |

#### 4. Zones

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 400 | General | built and tested | 9 | 400.11a, 400.7 |
| 401 | Library | built and tested | 1 | 401.2 |
| 402 | Hand | built and tested | 1 | 402.2 |
| 403 | Battlefield | built and tested | 1 | 403.4 |
| 404 | Graveyard | built and tested | 1 | 404.1, 404.2 |
| 405 | Stack | built and tested | 3 | 405.5 |
| 406 | Exile | built and tested | 1 | 406.3 |
| 407 | Ante | not built |  | Ante is played in no sanctioned format, and the engine plays none of its cards. |
| 408 | Command | built and tested | 1 | 408 |

#### 5. Turn structure

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 500 | General | built and tested | 1 | 500.4 |
| 501 | Beginning phase | built and tested | 1 | 501.1 |
| 502 | Untap step | built and tested | 3 | 502.3 |
| 503 | Upkeep step | built and tested | 3 | 503, 503.1 |
| 504 | Draw step | built and tested | 4 | 504.1 |
| 505 | Main phase | built and tested | 1 | 505.6b |
| 506 | Combat phase | built and tested | 6 | 506.1, 506.4 |
| 507 | Beginning of combat step | built and tested | 1 | 507.2 |
| 508 | Declare attackers step | built and tested | 12 | 508.1, 508.1a, 508.1f, 508.3, 508.5 |
| 509 | Declare blockers step | built and tested | 10 | 509.1, 509.1b, 509.1c, 509.1h, 509.3 |
| 510 | Combat damage step | built and tested | 12 | 510.1, 510.1c, 510.2, 510.4 |
| 511 | End of combat step | built and tested | 1 | 511 |
| 512 | Ending phase | built and tested | 1 | 512.1 |
| 513 | End step | built and tested | 2 | 513, 513.1 |
| 514 | Cleanup step | built and tested | 10 | 514.1, 514.2, 514.3a |

#### 6. Spells, abilities, and effects

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 601 | Casting spells | built and tested | 30 | 601.2, 601.2a, 601.2b, 601.2c, 601.2f, 601.2g, 601.2h |
| 602 | Activating activated abilities | built and tested | 10 | 602.2, 602.2b, 602.5a, 602.5d |
| 603 | Handling triggered abilities | built and tested | 30 | 603.10a, 603.2, 603.3, 603.3a, 603.3b, 603.3d, 603.4, 603.6a, 603.6c, 603.7, 603.7a, 603.7b |
| 604 | Handling static abilities | built and tested | 2 | 604.2, 604.3 |
| 605 | Mana abilities | built and tested | 6 | 605, 605.1b, 605.3a, 605.3b, 605.4a |
| 606 | Loyalty abilities | built and tested | 5 | 606, 606.3, 606.4 |
| 607 | Linked abilities | built and tested | 6 | 607.1, 607.2a |
| 608 | Resolving spells and abilities | built and tested | 7 | 608.2, 608.2b, 608.2c, 608.2h |
| 609 | Effects | built and tested | 1 | 609.3 |
| 610 | One-shot effects | built and tested | 1 | 610.3 |
| 611 | Continuous effects | built and tested | 2 | 611.2c, 611.3a |
| 612 | Text-changing effects | built and tested | 2 | 612.1 |
| 613 | Interaction of continuous effects | built and tested | 16 | 613.1b, 613.1c, 613.1d, 613.1e, 613.1f, 613.4a, 613.4b, 613.4c, 613.6, 613.7, 613.8a, 613.8b |
| 614 | Replacement effects | built and tested | 24 | 614.10, 614.11, 614.12, 614.12a, 614.15, 614.1a, 614.1b, 614.1c, 614.5, 614.6, 614.8 |
| 615 | Prevention effects | built and tested | 3 | 615.1 |
| 616 | Interaction of replacement and prevention effects | built and tested | 5 | 616.1, 616.1e, 616.1f |

#### 7. Additional rules

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 700 | General | built and tested | 3 | 700, 700.2 |
| 703 | Turn-based actions | built and tested | 2 | 703.4c, 703.4d |
| 704 | State-based actions | built and tested | 54 | 704.3, 704.4, 704.5a, 704.5b, 704.5c, 704.5d, 704.5e, 704.5f, 704.5g, 704.5h, 704.5i, 704.5j, 704.5k, 704.5m, 704.5n, 704.5p, 704.5q, 704.5s, 704.5v, 704.6c, 704.6d |
| 705 | Flipping a coin | built and tested | 2 | 705.1, 705.2, 705.3 |
| 706 | Rolling a die | not built |  | Needs an engine primitive the language lacks: an effect that rolls a die and reads the result. |
| 707 | Copying objects | built and tested | 19 | 707, 707.10, 707.2, 707.9, 707.9a, 707.9b |
| 708 | Face-down spells and permanents | built and tested | 3 | 708.2, 708.4, 708.8 |
| 709 | Split cards | built and tested | 2 | 709, 709.4, 709.4a |
| 710 | Flip cards | built and tested | 1 | 710 |
| 711 | Leveler cards | built and tested | 1 | 711 |
| 712 | Double-faced cards | built and tested | 5 | 712 |
| 713 | Meld cards | built and tested | 1 | 713.4, 713.5c, 713.8 |
| 714 | Substitute cards | not built |  | Substitute cards stand in for double-faced cards at a table; the engine deals the cards themselves. |
| 715 | Saga cards | built and tested | 4 | 715, 715.2, 715.3, 715.4 |
| 716 | Adventurer cards | built and tested | 1 | 716 |
| 717 | Class cards | built and tested | 1 | 717.1, 717.2, 717.2a, 717.2d |
| 718 | Attraction cards | not built |  | Needs an attraction deck or sticker sheets, which the runner does not deal. |
| 719 | Prototype cards | not built |  | Needs an engine primitive the language lacks: a card cast with a second set of mana cost, power, and toughness. |
| 720 | Case cards | not built |  | Needs an engine primitive the language lacks: a Case's solved designation, checked at its controller's end step. |
| 721 | Omen cards | not built |  | Needs an engine primitive the language lacks: an Omen spell shuffled into its owner's library as it resolves. |
| 722 | Station cards | not built |  | Needs an engine primitive the language lacks: a Spacecraft's charge counters and the station threshold. |
| 723 | Preparation cards | not built |  | Needs an engine primitive the language lacks: a Preparation card's two halves. |
| 724 | Controlling another player | built and tested | 1 | 724.1, 724.3, 724.4, 724.5 |
| 725 | Ending turns and phases | built and tested | 1 | 725.1, 725.2, 725.3 |
| 726 | The monarch | built and tested | 2 | 726.1, 726.2, 726.3, 726.4 |
| 727 | The initiative | built and tested | 1 | 727.1, 727.2, 727.3 |
| 728 | Restarting the game | built and tested | 1 | 728.1, 728.1a, 728.4, 728.5 |
| 729 | Rad counters | not built |  | Needs an engine primitive the language lacks: rad counters milled at the precombat main phase. |
| 730 | Subgames | not built |  | Subgames are played only by a card banned in every format. |
| 731 | Merging with permanents | not built |  | Needs an engine primitive the language lacks: a merged permanent made of several cards. |
| 732 | Day and night | built and tested | 1 | 732.1, 732.2a, 732.2b |
| 734 | Handling illegal actions | built and tested | 1 | 734.1, 734.2 |

#### 8. Multiplayer rules

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 800 | General | built and tested | 6 | 800.4, 800.4a |
| 801 | Limited range of influence | built and tested | 1 | 801.10, 801.2, 801.2b, 801.4 |
| 802 | Attack multiple players | built and tested | 1 | 802 |
| 803 | Attack left and attack right options | not built |  | A multiplayer option or variant not played yet: the engine plays free-for-all, with attacks on several players and the limited range of influence option. |
| 804 | Deploy creatures option | not built |  | A multiplayer option or variant not played yet: the engine plays free-for-all, with attacks on several players and the limited range of influence option. |
| 805 | Shared team turns option | not built |  | A multiplayer option or variant not played yet: the engine plays free-for-all, with attacks on several players and the limited range of influence option. |
| 806 | Free-for-all | built and tested | 2 | 806 |
| 807 | Grand melee variant | not built |  | A multiplayer option or variant not played yet: the engine plays free-for-all, with attacks on several players and the limited range of influence option. |
| 808 | Team vs. team variant | not built |  | A multiplayer option or variant not played yet: the engine plays free-for-all, with attacks on several players and the limited range of influence option. |
| 809 | Emperor variant | not built |  | A multiplayer option or variant not played yet: the engine plays free-for-all, with attacks on several players and the limited range of influence option. |
| 810 | Two-Headed Giant variant | not built |  | A multiplayer option or variant not played yet: the engine plays free-for-all, with attacks on several players and the limited range of influence option. |
| 811 | Alternating teams variant | not built |  | A multiplayer option or variant not played yet: the engine plays free-for-all, with attacks on several players and the limited range of influence option. |

#### 9. Commander

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 903 | Commander | built and tested | 5 | 903, 903.10a, 903.7, 903.8 |

#### 701. Keyword actions

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 701.2 | Activate | built and tested | 1 | 701.2a |
| 701.3 | Attach | built and tested | 1 | 701.3a |
| 701.4 | Behold | built and tested | 1 | 701.4a, 701.4b |
| 701.5 | Cast | built and tested | 1 | 701.5a |
| 701.6 | Counter | built and tested | 2 | 701.6a |
| 701.7 | Create | built and tested | 1 | 701.7a |
| 701.8 | Destroy | built and tested | 1 | 701.8a |
| 701.9 | Discard | built and tested | 3 | 701.9, 701.9a, 701.9b |
| 701.10 | Double | built and tested | 1 | 701.10 |
| 701.11 | Triple | built and tested | 1 | 701.11a, 701.11b |
| 701.12 | Exchange | built and tested | 2 | 701.12a, 701.12b, 701.12c |
| 701.13 | Exile | built and tested | 1 | 701.13a |
| 701.14 | Fight | built and tested | 1 | 701.14a, 701.14b |
| 701.15 | Goad | built and tested | 1 | 701.15a, 701.15b |
| 701.16 | Investigate | built and tested | 1 | 701.16a |
| 701.17 | Mill | built and tested | 1 | 701.17a |
| 701.18 | Play | built and tested | 1 | 701.18a |
| 701.19 | Regenerate | built and tested | 5 | 701.19 |
| 701.20 | Reveal | built and tested | 1 | 701.20a, 701.20b |
| 701.21 | Sacrifice | built and tested | 4 | 701.21, 701.21a |
| 701.22 | Scry | built and tested | 1 | 701.22a |
| 701.23 | Search | built and tested | 2 | 701.23 |
| 701.24 | Shuffle | built and tested | 2 | 701.24, 701.24a |
| 701.25 | Surveil | built and tested | 1 | 701.25a |
| 701.26 | Tap and untap | built and tested | 1 | 701.26a, 701.26b |
| 701.27 | Transform | built and tested | 3 | 701.27 |
| 701.28 | Convert | built and tested | 1 | 701.28a, 701.28c |
| 701.29 | Fateseal | built and tested | 1 | 701.29a |
| 701.30 | Clash | built and tested | 1 | 701.30a, 701.30b, 701.30c |
| 701.34 | Proliferate | built and tested | 1 | 701.34a |
| 701.35 | Detain | built and tested | 1 | 701.35a |
| 701.36 | Populate | built and tested | 1 | 701.36a |
| 701.37 | Monstrosity | built and tested | 1 | 701.37a, 701.37b |
| 701.38 | Vote | built and tested | 1 | 701.38a, 701.38d |
| 701.39 | Bolster | built and tested | 1 | 701.39a |
| 701.40 | Manifest | built and tested | 1 | 701.40a, 701.40b |
| 701.41 | Support | built and tested | 1 | 701.41a |
| 701.42 | Meld | built and tested | 1 | 701.42a, 701.42b |
| 701.43 | Exert | built and tested | 1 | 701.43a, 701.43b |
| 701.44 | Explore | built and tested | 1 | 701.44a |
| 701.45 | Assemble | not built |  | Assembling needs a Contraption deck, which the runner does not deal. |
| 701.46 | Adapt | built and tested | 1 | 701.46a |
| 701.47 | Amass | built and tested | 1 | 701.47a |
| 701.48 | Learn | built and tested | 1 | 701.48a |
| 701.49 | Venture into the dungeon | built and tested | 2 | 701.49a, 701.49b |
| 701.50 | Connive | built and tested | 1 | 701.50a, 701.50c |
| 701.51 | Open an Attraction | not built |  | Needs an attraction deck or sticker sheets, which the runner does not deal. |
| 701.52 | Roll to visit your Attractions | not built |  | Needs an attraction deck or sticker sheets, which the runner does not deal. |
| 701.53 | Incubate | built and tested | 1 | 701.53a, 701.53b |
| 701.54 | The Ring tempts you | not built |  | Needs an engine primitive the language lacks: the Ring emblem and its ring-bearer designation. |
| 701.55 | Face a villainous choice | not built |  | Needs an engine primitive the language lacks: a choice between two effects made by an opponent. |
| 701.56 | Time travel | built and tested | 1 | 701.56a |
| 701.57 | Discover | built and tested | 1 | 701.57a |
| 701.58 | Cloak | built and tested | 1 | 701.58a |
| 701.59 | Collect evidence | built and tested | 1 | 701.59a |
| 701.60 | Suspect | built and tested | 1 | 701.60a, 701.60c |
| 701.61 | Forage | built and tested | 1 | 701.61a |
| 701.62 | Manifest dread | built and tested | 1 | 701.62a |
| 701.63 | Endure | built and tested | 1 | 701.63a |
| 701.64 | Harness | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |
| 701.65 | Airbend | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |
| 701.66 | Earthbend | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |
| 701.67 | Waterbend | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |
| 701.68 | Blight | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |
| 701.69 | Heal | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |
| 701.70 | Recruit | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |
| 701.71 | Empower Jace | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |
| 701.72 | Assimilate | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |

#### 702. Keyword abilities

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 702.2 | Deathtouch | built and tested | 2 | 702.2, 702.2c |
| 702.3 | Defender | built and tested | 1 | 702.3 |
| 702.4 | Double strike | built and tested | 2 | 702.4 |
| 702.5 | Enchant | built and tested | 4 | 702.5a |
| 702.6 | Equip | built and tested | 2 | 702.6a |
| 702.7 | First strike | built and tested | 2 | 702.7 |
| 702.8 | Flash | built and tested | 1 | 702.8a |
| 702.9 | Flying | built and tested | 1 | 702.9 |
| 702.10 | Haste | built and tested | 1 | 702.10 |
| 702.11 | Hexproof | built and tested | 3 | 702.11b |
| 702.12 | Indestructible | built and tested | 3 | 702.12, 702.12b |
| 702.13 | Intimidate | built and tested | 1 | 702.13b |
| 702.14 | Landwalk | built and tested | 2 | 702.14, 702.14c |
| 702.15 | Lifelink | built and tested | 1 | 702.15 |
| 702.16 | Protection | built and tested | 7 | 702.16, 702.16b, 702.16c, 702.16e, 702.16j |
| 702.17 | Reach | built and tested | 1 | 702.17 |
| 702.18 | Shroud | built and tested | 1 | 702.18a |
| 702.19 | Trample | built and tested | 4 | 702.19, 702.19b |
| 702.20 | Vigilance | built and tested | 1 | 702.20 |
| 702.21 | Ward | built and tested | 1 | 702.21 |
| 702.22 | Banding | built and tested | 1 | 702.22a, 702.22c, 702.22h, 702.22k |
| 702.23 | Rampage | built and tested | 1 | 702.23a |
| 702.24 | Cumulative upkeep | built and tested | 1 | 702.24a |
| 702.25 | Flanking | built and tested | 1 | 702.25a |
| 702.26 | Phasing | built and tested | 2 | 702.26a, 702.26b, 702.26d, 702.26e |
| 702.27 | Buyback | built and tested | 1 | 702.27a |
| 702.28 | Shadow | built and tested | 1 | 702.28b |
| 702.29 | Cycling | built and tested | 1 | 702.29a |
| 702.30 | Echo | built and tested | 1 | 702.30a |
| 702.31 | Horsemanship | built and tested | 1 | 702.31b |
| 702.32 | Fading | built and tested | 1 | 702.32a |
| 702.33 | Kicker | built and tested | 1 | 702.33a, 702.33d |
| 702.34 | Flashback | built and tested | 2 | 702.34a |
| 702.35 | Madness | built and tested | 2 | 702.35a |
| 702.36 | Fear | built and tested | 1 | 702.36b |
| 702.37 | Morph | built and tested | 2 | 702.37a, 702.37b |
| 702.38 | Amplify | built and tested | 1 | 702.38a |
| 702.39 | Provoke | built and tested | 1 | 702.39a |
| 702.40 | Storm | built and tested | 2 | 702.40a |
| 702.41 | Affinity | built and tested | 1 | 702.41a |
| 702.42 | Entwine | built and tested | 1 | 702.42a |
| 702.43 | Modular | built and tested | 1 | 702.43a |
| 702.44 | Sunburst | built and tested | 1 | 702.44a |
| 702.45 | Bushido | built and tested | 2 | 702.45a |
| 702.46 | Soulshift | built and tested | 1 | 702.46a |
| 702.47 | Splice | built and tested | 1 | 702.47a, 702.47b |
| 702.48 | Offering | not built |  | Needs an engine primitive the language lacks: an alternative cost lowered by the mana cost of the permanent sacrificed for it, at instant speed. |
| 702.49 | Ninjutsu | built and tested | 1 | 702.49a, 702.49c |
| 702.50 | Epic | built and tested | 1 | 702.50a |
| 702.51 | Convoke | built and tested | 2 | 702.51a |
| 702.52 | Dredge | built and tested | 2 | 702.52a, 702.52b |
| 702.53 | Transmute | built and tested | 1 | 702.53a |
| 702.54 | Bloodthirst | built and tested | 1 | 702.54a |
| 702.55 | Haunt | built and tested | 1 | 702.55a, 702.55c |
| 702.56 | Replicate | built and tested | 1 | 702.56a, 702.56b |
| 702.57 | Forecast | built and tested | 1 | 702.57a, 702.57b |
| 702.58 | Graft | built and tested | 1 | 702.58a |
| 702.59 | Recover | built and tested | 1 | 702.59a |
| 702.60 | Ripple | built and tested | 1 | 702.60a |
| 702.61 | Split second | built and tested | 2 | 702.61a, 702.61b |
| 702.62 | Suspend | built and tested | 3 | 702.62a, 702.62b |
| 702.63 | Vanishing | built and tested | 1 | 702.63a |
| 702.64 | Absorb | built and tested | 1 | 702.64a, 702.64b |
| 702.65 | Aura swap | built and tested | 1 | 702.65a |
| 702.66 | Delve | built and tested | 2 | 702.66a |
| 702.67 | Fortify | built and tested | 1 | 702.67a |
| 702.68 | Frenzy | built and tested | 1 | 702.68a |
| 702.69 | Gravestorm | built and tested | 1 | 702.69a |
| 702.70 | Poisonous | built and tested | 1 | 702.70a |
| 702.71 | Transfigure | built and tested | 1 | 702.71a |
| 702.72 | Champion | built and tested | 1 | 702.72a, 702.72b |
| 702.73 | Changeling | built and tested | 1 | 702.73a |
| 702.74 | Evoke | built and tested | 2 | 702.74a |
| 702.75 | Hideaway | built and tested | 1 | 702.75a |
| 702.76 | Prowl | not built |  | Needs an engine primitive the language lacks: the creature types of the creatures that dealt combat damage this turn, in the game's history. |
| 702.77 | Reinforce | built and tested | 1 | 702.77a |
| 702.78 | Conspire | built and tested | 1 | 702.78a |
| 702.79 | Persist | built and tested | 3 | 702.79a |
| 702.80 | Wither | built and tested | 1 | 702.80a |
| 702.81 | Retrace | built and tested | 2 | 702.81a |
| 702.82 | Devour | not built |  | Needs an engine primitive the language lacks: sacrificing any number of creatures as a permanent enters, and counting them. |
| 702.83 | Exalted | built and tested | 2 | 702.83a, 702.83b |
| 702.84 | Unearth | built and tested | 2 | 702.84a |
| 702.85 | Cascade | built and tested | 1 | 702.85a |
| 702.86 | Annihilator | built and tested | 1 | 702.86a |
| 702.87 | Level up | built and tested | 1 | 702.87a |
| 702.88 | Rebound | not built |  | Needs an engine primitive the language lacks: a condition that the spell was cast from its owner's hand. |
| 702.89 | Umbra armor | not built |  | Needs an engine primitive the language lacks: an effect that removes all damage from a permanent. |
| 702.90 | Infect | built and tested | 2 | 702.90b, 702.90c |
| 702.91 | Battle cry | built and tested | 1 | 702.91a |
| 702.92 | Living weapon | built and tested | 1 | 702.92a |
| 702.93 | Undying | built and tested | 3 | 702.93a |
| 702.94 | Miracle | not built |  | Needs an engine primitive the language lacks: revealing the first card drawn in a turn as it is drawn. |
| 702.95 | Soulbond | not built |  | Needs an engine primitive the language lacks: pairing two creatures. |
| 702.96 | Overload | not built |  | Needs an engine primitive the language lacks: a spell whose targets become every object it could target. |
| 702.97 | Scavenge | built and tested | 1 | 702.97a |
| 702.98 | Unleash | not built |  | Needs an engine primitive the language lacks: counters a permanent's controller may choose not to have it enter with. |
| 702.99 | Cipher | not built |  | Needs an engine primitive the language lacks: a card encoded on a creature and cast again as a copy. |
| 702.100 | Evolve | built and tested | 1 | 702.100a |
| 702.101 | Extort | not built |  | Needs an engine primitive the language lacks: a cost paid as an ability resolves, with effects done only if it is paid. |
| 702.102 | Fuse | built and tested | 1 | 702.102a, 702.102c, 702.102d |
| 702.103 | Bestow | not built |  | Needs an engine primitive the language lacks: a creature card cast as an Aura. |
| 702.104 | Tribute | not built |  | Needs an engine primitive the language lacks: a choice between two effects made by an opponent. |
| 702.105 | Dethrone | not built |  | Needs an engine primitive the language lacks: the most life any player has, to compare the defending player's with. |
| 702.107 | Outlast | built and tested | 1 | 702.107a |
| 702.108 | Prowess | built and tested | 1 | 702.108a |
| 702.109 | Dash | built and tested | 2 | 702.109a |
| 702.110 | Exploit | not built |  | Needs an engine primitive the language lacks: the event of a creature exploiting another, even itself. |
| 702.111 | Menace | built and tested | 2 | 702.111 |
| 702.112 | Renown | built and tested | 1 | 702.112a |
| 702.113 | Awaken | not built |  | Needs an engine primitive the language lacks: a target and effects a spell has only when cast for an alternative cost. |
| 702.114 | Devoid | built and tested | 1 | 702.114a |
| 702.115 | Ingest | built and tested | 1 | 702.115a |
| 702.116 | Myriad | not built |  | Needs an engine primitive the language lacks: token copies put onto the battlefield attacking other players. |
| 702.117 | Surge | not built |  | Needs an engine primitive the language lacks: an alternative cost open only once its caster has cast another spell this turn. |
| 702.118 | Skulk | built and tested | 1 | 702.118b |
| 702.119 | Emerge | not built |  | Needs an engine primitive the language lacks: an alternative cost lowered by the mana value of the creature sacrificed for it. |
| 702.120 | Escalate | not built |  | Needs an engine primitive the language lacks: modes chosen with an extra cost for each beyond the first. |
| 702.121 | Melee | not built |  | Needs an engine primitive the language lacks: the number of opponents attacked this combat. |
| 702.122 | Crew | built and tested | 1 | 702.122a |
| 702.123 | Fabricate | built and tested | 1 | 702.123a |
| 702.124 | Partner | built and tested | 1 | 702.124h |
| 702.125 | Undaunted | not built |  | Needs an engine primitive the language lacks: a cost reduction counted for each opponent. |
| 702.126 | Improvise | built and tested | 1 | 702.126a |
| 702.127 | Aftermath | not built |  | Needs an engine primitive the language lacks: a split card whose halves are each cast only from their own zone. |
| 702.128 | Embalm | not built |  | Needs an engine primitive the language lacks: a token copy of the card exiled to pay the cost, with no mana cost. |
| 702.129 | Eternalize | not built |  | Needs an engine primitive the language lacks: a token copy of the card exiled to pay the cost, with no mana cost. |
| 702.130 | Afflict | built and tested | 2 | 702.130a |
| 702.131 | Ascend | not built |  | Needs an engine primitive the language lacks: the city's blessing, a designation every player may have at once. |
| 702.132 | Assist | not built |  | Needs an engine primitive the language lacks: another player paying part of a spell's cost. |
| 702.133 | Jump-start | built and tested | 1 | 702.133a |
| 702.134 | Mentor | built and tested | 2 | 702.134a |
| 702.135 | Afterlife | built and tested | 2 | 702.135a |
| 702.136 | Riot | not built |  | Needs an engine primitive the language lacks: a choice, as a permanent enters, between a +1/+1 counter and haste. |
| 702.137 | Spectacle | not built |  | Needs an engine primitive the language lacks: an alternative cost open only once an opponent has lost life this turn. |
| 702.138 | Escape | built and tested | 2 | 702.138a, 702.138c |
| 702.139 | Companion | built and tested | 1 | 702.139a |
| 702.140 | Mutate | not built |  | Needs an engine primitive the language lacks: a merged permanent made of several cards. |
| 702.141 | Encore | not built |  | Needs an engine primitive the language lacks: token copies put onto the battlefield attacking each opponent. |
| 702.142 | Boast | not built |  | Needs an engine primitive the language lacks: whether a creature attacked this turn. |
| 702.143 | Foretell | built and tested | 1 | 702.143a |
| 702.144 | Demonstrate | not built |  | Needs an engine primitive the language lacks: a copy of a spell given to an opponent. |
| 702.145 | Daybound and nightbound | built and tested | 1 | 702.145a, 702.145c, 702.145d, 702.145f |
| 702.146 | Disturb | not built |  | Needs an engine primitive the language lacks: an alternative cost that casts the card transformed. |
| 702.147 | Decayed | built and tested | 2 | 702.147a |
| 702.148 | Cleave | not built |  | Needs an engine primitive the language lacks: a spell whose text changes when an alternative cost is paid. |
| 702.149 | Training | built and tested | 2 | 702.149a |
| 702.150 | Compleated | not built |  | Needs an engine primitive the language lacks: Phyrexian mana paid with loyalty. |
| 702.151 | Reconfigure | not built |  | Needs an engine primitive the language lacks: an Equipment creature that stops being a creature while attached. |
| 702.152 | Blitz | built and tested | 1 | 702.152a |
| 702.153 | Casualty | built and tested | 1 | 702.153a |
| 702.154 | Enlist | not built |  | Needs an engine primitive the language lacks: an optional cost paid as a creature attacks, by tapping one that does not. |
| 702.155 | Read ahead | not built |  | Needs an engine primitive the language lacks: a Saga entering with the chapter its controller chooses. |
| 702.156 | Ravenous | built and tested | 1 | 702.156a |
| 702.157 | Squad | built and tested | 2 | 702.157a |
| 702.158 | Space sculptor | not built |  | Needs an attraction deck or sticker sheets, which the runner does not deal. |
| 702.159 | Visit | not built |  | Needs an attraction deck or sticker sheets, which the runner does not deal. |
| 702.160 | Prototype | not built |  | Needs an engine primitive the language lacks: a card cast with a second set of mana cost, power, and toughness. |
| 702.161 | Living metal | built and tested | 2 | 702.161a |
| 702.162 | More Than Meets the Eye | not built |  | Needs an engine primitive the language lacks: an alternative cost that casts the card transformed. |
| 702.163 | For Mirrodin! | built and tested | 1 | 702.163a |
| 702.164 | Toxic | built and tested | 1 | 702.164 |
| 702.165 | Backup | not built |  | Needs an engine primitive the language lacks: the abilities printed after a keyword, given to another creature. |
| 702.166 | Bargain | built and tested | 1 | 702.166a, 702.166b |
| 702.167 | Craft | not built |  | Needs an engine primitive the language lacks: a cost exiling materials from permanents and graveyard cards together. |
| 702.168 | Disguise | built and tested | 1 | 702.168a |
| 702.169 | Solved | not built |  | Needs an engine primitive the language lacks: a Case's solved designation, checked at its controller's end step. |
| 702.170 | Plot | built and tested | 1 | 702.170a |
| 702.171 | Saddle | not built |  | Needs an engine primitive the language lacks: a designation that lasts until the end of the turn. |
| 702.172 | Spree | not built |  | Needs an engine primitive the language lacks: modes each with an extra cost. |
| 702.173 | Freerunning | not built |  | Needs an engine primitive the language lacks: which creatures dealt combat damage this turn. |
| 702.174 | Gift | not built |  | Needs an engine primitive the language lacks: a gift given to an opponent of the caster's choice. |
| 702.175 | Offspring | built and tested | 1 | 702.175a |
| 702.176 | Impending | built and tested | 2 | 702.176a |
| 702.177 | Exhaust | not built |  | Needs an engine primitive the language lacks: an activated ability that may be activated once, counted as it is. |
| 702.178 | Max speed | not built |  | Needs an engine primitive the language lacks: each player's speed, which rises once a turn. |
| 702.179 | Start your engines! | not built |  | Needs an engine primitive the language lacks: each player's speed, which rises once a turn. |
| 702.180 | Harmonize | not built |  | Needs an engine primitive the language lacks: a cost reduced by the power of a creature tapped to pay it. |
| 702.181 | Mobilize | not built |  | Needs an engine primitive the language lacks: tokens created tapped and attacking. |
| 702.182 | Job select | built and tested | 1 | 702.182a |
| 702.183 | Tiered | not built |  | Needs an engine primitive the language lacks: modes each with an extra cost. |
| 702.184 | Station | not built |  | Needs an engine primitive the language lacks: a Spacecraft's charge counters and the station threshold. |
| 702.185 | Warp | built and tested | 2 | 702.185a |
| 702.186 | ∞ (Infinity) | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |
| 702.187 | Mayhem | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |
| 702.188 | Web-slinging | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |
| 702.189 | Firebending | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |
| 702.190 | Sneak | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |
| 702.191 | Increment | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |
| 702.192 | Paradigm | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |
| 702.193 | Power-up | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |
| 702.194 | Teamwork | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |
| 702.195 | Storied | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |
| 702.196 | Beam me up | not built |  | One of the newest keywords: its rules still need reading, then a behaviour and a scenario. |

Of 16 rules outside the headline: 1 built and tested; 0 built, untested; 15 not built.

#### Casual variants other than Commander

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 211 | Hand modifier | not built |  | A casual variant other than free-for-all and Commander, which the engine does not play. |
| 212 | Life modifier | not built |  | A casual variant other than free-for-all and Commander, which the engine does not play. |
| 311 | Planes | not built |  | A casual variant other than free-for-all and Commander, which the engine does not play. |
| 312 | Phenomena | not built |  | A casual variant other than free-for-all and Commander, which the engine does not play. |
| 313 | Vanguards | not built |  | A casual variant other than free-for-all and Commander, which the engine does not play. |
| 314 | Schemes | not built |  | A casual variant other than free-for-all and Commander, which the engine does not play. |
| 315 | Conspiracies | not built |  | A casual variant other than free-for-all and Commander, which the engine does not play. |
| 701.31 | Planeswalk | not built |  | A casual variant other than free-for-all and Commander, which the engine does not play. |
| 701.32 | Set in motion | not built |  | A casual variant other than free-for-all and Commander, which the engine does not play. |
| 701.33 | Abandon | not built |  | A casual variant other than free-for-all and Commander, which the engine does not play. |
| 702.106 | Hidden agenda | not built |  | A casual variant other than free-for-all and Commander, which the engine does not play. |
| 901 | Planechase | not built |  | A casual variant other than free-for-all and Commander, which the engine does not play. |
| 902 | Vanguard | not built |  | A casual variant other than free-for-all and Commander, which the engine does not play. |
| 904 | Archenemy | not built |  | A casual variant other than free-for-all and Commander, which the engine does not play. |
| 905 | Conspiracy draft | not built |  | A casual variant other than free-for-all and Commander, which the engine does not play. |

#### Out of scope: the players' shortcuts, since the engine plays every action explicitly and never needs them

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 733 | Taking shortcuts | built and tested | 1 | 733.4 |

#### The hardest cards

Real cards whose rules are among the hardest to play right, each hard interaction a row. It is built and tested when its scenarios pass, and not built when the engine lacks a primitive, which the last column names.

| Card | The hard interaction | Rules | Status | Scenarios, or why it is not built |
| --- | --- | --- | --- | --- |
| Humility with Opalescence | Opalescence makes Humility a creature, so Humility's effect reaches Humility itself and goes on applying after it takes Humility's ability away; both set base power and toughness, so the one that entered last decides Humility's size. | 613.1d, 613.1f, 613.4b, 613.6, 613.7 | built and tested | `humility-then-opalescence`, `opalescence-then-humility` |
| Mindslaver | Its controller makes every decision the targeted player would make during that player's next turn, seeing what that player sees. | 724.1, 724.3, 724.4, 724.5 | built and tested | `mindslaver-controls-the-next-turn` |
| Panglacial Wurm | It may be cast from the library while its owner searches it, in the middle of the searching spell's resolution and before the shuffle that ends it; it resolves after that spell. | 601.2, 608.2, 701.23, 701.24 | built and tested | `panglacial-wurm-cast-while-searching` |
| Worldgorger Dragon | What it exiles as it enters returns as new, untapped objects when it leaves; destroyed before its enters ability resolves, it returns nothing and the exile is for good. | 603.6a, 603.10a, 607.2a, 400.7, 603.3b, 113.7a | built and tested | `worldgorger-dragon-returns-what-it-exiled`, `worldgorger-dragon-leaves-first` |
| Worldgorger Dragon with Animate Dead | Animate Dead returns the Dragon, the Dragon exiles Animate Dead, the Dragon is sacrificed, and Animate Dead returns to enchant a creature card in a graveyard: a loop that goes on until a player breaks it, as by having Animate Dead enchant another creature card, and that is a draw when no player can. | 303.4a, 702.5a, 704.5m, 104.4b, 303.4f, 603.10a | built and tested | `animate-dead-returns-a-creature`, `worldgorger-dragon-and-animate-dead-loop`, `animate-dead-breaks-the-loop` |
| Teferi's Protection | Until its caster's next turn their life total can't change and they have protection from everything, so no opponent's spell targets them and no Aura enchants them, and every permanent they control phases out, with what is attached to it. | 119.7, 119.8, 702.16e, 702.16j, 702.26b, 702.16b, 303.4c, 702.16c | built and tested | `teferis-protection`, `teferis-protection-against-targets`, `teferis-protection-against-curses` |
| Karn Liberated | Its last loyalty ability restarts the game, and the non-Aura permanent cards exiled with Karn are put onto the battlefield under its controller's control once the new game begins; its first makes a target player choose a card of their hand to exile. | 728.1, 728.1a, 728.4, 728.5, 103.8a, 606.3 | built and tested | `karn-liberated-restarts-the-game` |
| Sakashima the Impostor | It enters as a copy of a creature except that its name is its own, it is legendary, and it has an ability to return to its owner's hand; the exceptions are part of what a copy of it copies, so the legend rule sees the name. | 707.2, 707.9b, 704.5j | built and tested | `sakashima-keeps-its-own-name`, `sakashima-copies-meet-the-legend-rule` |
| Sakashima of a Thousand Faces | It enters as a copy of another creature its controller controls except that it keeps its own abilities: partner, so a copy can be a commander's partner, and that the legend rule does not apply to its controller's permanents, so it can copy a legend. | 704.5j, 707.9a, 702.124h | built and tested | `sakashima-of-a-thousand-faces-turns-off-the-legend-rule`, `sakashima-of-a-thousand-faces-copy-keeps-partner` |
| Painter's Servant | As it enters its controller chooses a colour, and every card in every zone, every spell, and every permanent is that colour too, so a card that cares about one colour sees all. | 105.3, 613.1e, 614.1c, 614.12a | built and tested | `painters-servant-colours-every-card` |
<!-- coverage: end -->

### Flesh and Blood

This table is written the same way from the Flesh and Blood scenarios. It lists the sections of Flesh and Blood's comprehensive rules (as published at rules.fabtcg.com, read on 2 December 2026) and the keywords most often printed, with the same marks.

<!-- fab coverage: start -->
Of 114 rules: 114 built and tested; 0 built, untested; 0 not built.

#### 1. Game concepts

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 1.0 | General | built and tested | 2 | 1.0.1a, 1.0.2 |
| 1.1 | Players | built and tested | 2 | 1.1.3, 1.1.5 |
| 1.2 | Objects | built and tested | 3 | 1.2.1, 1.2.2b, 1.2.2c |
| 1.3 | Cards | built and tested | 3 | 1.3.2a, 1.3.2c, 1.3.2d, 1.3.4 |
| 1.4 | Attacks | built and tested | 3 | 1.4.3, 1.4.5, 1.4.5a |
| 1.5 | Macros | built and tested | 1 | 1.5.1, 1.5.1a, 1.5.1b, 1.5.2, 1.5.3 |
| 1.6 | Layers | built and tested | 2 | 1.6.1, 1.6.2a, 1.6.2b |
| 1.7 | Abilities | built and tested | 2 | 1.7.3a, 1.7.3c, 1.7.4, 1.7.4h |
| 1.8 | Effects | built and tested | 4 | 1.8.4, 1.8.5, 1.8.5a, 1.8.5d |
| 1.9 | Events | built and tested | 1 | 1.9.1 |
| 1.10 | Game state | built and tested | 1 | 1.10.2a |
| 1.11 | Priority | built and tested | 1 | 1.11.3, 1.11.4a |
| 1.12 | Numbers and symbols | built and tested | 1 | 1.12.4a, 1.12.4d |
| 1.13 | Assets | built and tested | 4 | 1.13.2, 1.13.2a, 1.13.3, 1.13.3a |
| 1.14 | Costs | built and tested | 3 | 1.14.2b, 1.14.2d, 1.14.3, 1.14.3b |
| 1.15 | Counters | built and tested | 1 | 1.15.1, 1.15.2a |

#### 2. Object properties

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 2.1 | Color | built and tested | 1 | 2.1.1, 2.1.2, 2.1.2a |
| 2.2 | Cost | built and tested | 2 | 2.2.1, 2.2.2, 2.2.3 |
| 2.3 | Defense | built and tested | 2 | 2.3.1, 2.3.3 |
| 2.4 | Intellect | built and tested | 1 | 2.4.1 |
| 2.5 | Life | built and tested | 4 | 2.5.1, 2.5.1a, 2.5.3a, 2.5.3b, 2.5.3e, 2.5.3f |
| 2.6 | Metatype | built and tested | 1 | 2.6.1, 2.6.2, 2.6.3, 2.6.6 |
| 2.7 | Name | built and tested | 3 | 2.7.1, 2.7.3, 2.7.5 |
| 2.8 | Pitch | built and tested | 1 | 2.8.1 |
| 2.9 | Power | built and tested | 2 | 2.9.1, 2.9.3 |
| 2.10 | Subtypes | built and tested | 2 | 2.10.1, 2.10.3, 2.10.6a, 2.10.6b |
| 2.11 | Supertypes | built and tested | 1 | 2.11.1, 2.11.3 |
| 2.12 | Text box | built and tested | 1 | 2.12.3, 2.12.3a, 2.12.3b |
| 2.13 | Traits | built and tested | 1 | 2.13.1, 2.13.2, 2.13.3, 2.13.4 |
| 2.14 | Type box | built and tested | 1 | 2.14.1, 2.14.1a |
| 2.15 | Types | built and tested | 2 | 2.15.1, 2.15.6 |

#### 3. Zones

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 3.0 | General | built and tested | 2 | 3.0.2, 3.0.5a |
| 3.1 | Arena | built and tested | 3 | 3.1.1, 3.1.2 |
| 3.2 | Arms | built and tested | 1 | 3.2.2 |
| 3.3 | Arsenal | built and tested | 2 | 3.3.1, 3.3.2, 3.3.4 |
| 3.4 | Banished | built and tested | 2 | 3.4.1, 3.4.2 |
| 3.5 | Chest | built and tested | 1 | 3.5.2 |
| 3.6 | Combat chain | built and tested | 1 | 3.6.4 |
| 3.7 | Deck | built and tested | 3 | 3.7.1, 3.7.4, 3.7.5, 3.7.6 |
| 3.8 | Graveyard | built and tested | 3 | 3.8.1, 3.8.2 |
| 3.9 | Hand | built and tested | 1 | 3.9.1, 3.9.2 |
| 3.10 | Head | built and tested | 1 | 3.10.2 |
| 3.11 | Hero | built and tested | 1 | 3.11.4 |
| 3.12 | Legs | built and tested | 1 | 3.12.2 |
| 3.13 | Permanent | built and tested | 2 | 3.13.1, 3.13.2 |
| 3.14 | Pitch | built and tested | 2 | 3.14.1 |
| 3.15 | Stack | built and tested | 1 | 3.15.7 |
| 3.16 | Weapon | built and tested | 1 | 3.16.2a |

#### 4. Game structure

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 4.0 | General | built and tested | 3 | 4.0.1, 4.0.3a, 4.0.3b |
| 4.1 | Starting a game | built and tested | 2 | 4.1.10, 4.1.2, 4.1.4a, 4.1.5, 4.1.8 |
| 4.2 | Start phase | built and tested | 1 | 4.2.1, 4.2.2, 4.2.3 |
| 4.3 | Action phase | built and tested | 2 | 4.3.2, 4.3.4 |
| 4.4 | End phase | built and tested | 4 | 4.4.2, 4.4.3a, 4.4.3b, 4.4.3c, 4.4.3d, 4.4.3e, 4.4.3f, 4.4.4 |
| 4.5 | Ending a game | built and tested | 3 | 4.5.1a, 4.5.2a, 4.5.3a, 4.5.4a |

#### 5. Layers, cards, and abilities

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 5.1 | Playing cards | built and tested | 6 | 5.1.1a, 5.1.2, 5.1.2c, 5.1.6b, 5.1.7, 5.1.7a |
| 5.2 | Activated abilities | built and tested | 1 | 5.2.1a |
| 5.3 | Resolution abilities and resolving layers | built and tested | 2 | 5.3.1a, 5.3.5 |
| 5.4 | Static abilities | built and tested | 2 | 5.4.1, 5.4.2, 5.4.3 |

#### 6. Effects

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 6.1 | Discrete effects | built and tested | 1 | 6.1.1, 6.1.2 |
| 6.2 | Continuous effects | built and tested | 4 | 6.2.1, 6.2.3, 6.2.3a |
| 6.3 | Continuous effect interactions | built and tested | 3 | 6.3.1, 6.3.2, 6.3.3, 6.3.4, 6.3.6, 6.3.7 |
| 6.4 | Replacement effects | built and tested | 2 | 6.4.1, 6.4.10, 6.4.10a, 6.4.10i, 6.4.2, 6.4.4, 6.4.9 |
| 6.5 | Replacement effect interactions | built and tested | 2 | 6.5.1, 6.5.2, 6.5.2a, 6.5.3, 6.5.4, 6.5.5, 6.5.6 |
| 6.6 | Triggered effects | built and tested | 2 | 6.6.4, 6.6.5, 6.6.6 |

#### 7. Combat

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 7.0 | General | built and tested | 4 | 7.0.1a, 7.0.2a, 7.0.3a, 7.0.5a, 7.0.5e |
| 7.1 | Layer step | built and tested | 1 | 7.1.2a |
| 7.2 | Attack step | built and tested | 3 | 7.2.2a, 7.2.2b, 7.2.3a |
| 7.3 | Defend step | built and tested | 2 | 7.3.2a, 7.3.2b, 7.3.2d |
| 7.4 | Reaction step | built and tested | 3 | 7.4.2a, 7.4.2b, 7.4.2c, 7.4.2d |
| 7.5 | Damage step | built and tested | 4 | 7.5.2, 7.5.5, 7.5.5b |
| 7.6 | Resolution step | built and tested | 2 | 7.6.2, 7.6.3a, 7.6.3b |
| 7.7 | Close step | built and tested | 2 | 7.7.3, 7.7.5, 7.7.6 |

#### 8. Keywords

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 8.1.1 | Action | built and tested | 4 | 8.1.1a, 8.1.1b, 8.1.1c, 8.1.1d |
| 8.1.2 | Attack reaction | built and tested | 1 | 8.1.2a, 8.1.2b |
| 8.1.3 | Defense reaction | built and tested | 1 | 8.1.3a, 8.1.3b |
| 8.1.4 | Equipment | built and tested | 1 | 8.1.4b |
| 8.1.5 | Hero | built and tested | 2 | 8.1.5a, 8.1.5b |
| 8.1.6 | Instant | built and tested | 1 | 8.1.6a |
| 8.1.7 | Resource | built and tested | 1 | 8.1.7, 8.1.7a |
| 8.1.8 | Token | built and tested | 1 | 8.1.8 |
| 8.1.9 | Weapon | built and tested | 1 | 8.1.9 |
| 8.2.3 | Attack | built and tested | 1 | 8.2.3b |
| 8.2.4 | Aura | built and tested | 1 | 8.2.4a |
| 8.2.5 | Item | built and tested | 1 | 8.2.5, 8.2.5a, 8.2.5b |
| 8.2.8 | Ally | built and tested | 3 | 8.2.8, 8.2.8a, 8.2.8b, 8.2.8c, 8.2.8d, 8.2.8e |
| 8.3.1 | Attack | built and tested | 2 | 8.3.1, 8.3.1a |
| 8.3.2 | Battleworn | built and tested | 1 | 8.3.2 |
| 8.3.3 | Blade break | built and tested | 1 | 8.3.3 |
| 8.3.4 | Dominate | built and tested | 1 | 8.3.4, 8.3.4a, 8.3.4b |
| 8.3.5 | Go again | built and tested | 2 | 8.3.5a, 8.3.5b |
| 8.3.6 | Legendary | built and tested | 1 | 8.3.6 |
| 8.3.7 | Specialization | built and tested | 1 | 8.3.7 |
| 8.3.8 | Arcane barrier | built and tested | 1 | 8.3.8 |
| 8.3.10 | Temper | built and tested | 1 | 8.3.10 |
| 8.3.22 | Overpower | built and tested | 1 | 8.3.22, 8.3.22a |
| 8.3.23 | Piercing | built and tested | 1 | 8.3.23 |
| 8.4.1 | Combo | built and tested | 1 | 8.4.1 |
| 8.5.1 | Banish | built and tested | 1 | 8.5.1 |
| 8.5.2 | Create | built and tested | 1 | 8.5.2 |
| 8.5.3 | Deal | built and tested | 1 | 8.5.3 |
| 8.5.4 | Destroy | built and tested | 1 | 8.5.4 |
| 8.5.5 | Discard | built and tested | 1 | 8.5.5 |
| 8.5.6 | Draw | built and tested | 2 | 8.5.6 |
| 8.5.7 | Gain | built and tested | 2 | 8.5.7, 8.5.7a |
| 8.5.8 | Gets | built and tested | 2 | 8.5.8 |
| 8.5.10 | Intimidate | built and tested | 1 | 8.5.10, 8.5.10a |
| 8.5.15 | Put and return | built and tested | 2 | 8.5.15 |
| 8.5.19 | Search | built and tested | 1 | 8.5.19, 8.5.19b |
| 8.5.20 | Shuffle | built and tested | 1 | 8.5.20 |
| 8.5.44 | Pitch | built and tested | 2 | 8.5.44, 8.5.44a |

#### 9. Additional rules

| Rule | Name | Status | Scenarios | Numbers cited, or why it is not built |
| --- | --- | --- | --- | --- |
| 9.1 | Double-faced cards | built and tested | 1 | 9.1.1, 9.1.2, 9.1.3, 9.1.3b |
| 9.2 | Split-cards | built and tested | 1 | 9.2.1, 9.2.2, 9.2.2a, 9.2.3 |
| 9.3 | Marked | built and tested | 1 | 9.3.1, 9.3.2, 9.3.2b, 9.3.3 |
| 9.4 | Living Legend | built and tested | 1 | 9.4 |
<!-- fab coverage: end -->

## What is not built

In the order real games need it:

1. **Casting, what is left**: a split card's combined name, and casting a modal double-faced or split card's other half from anywhere but a hand.
2. **Keyword actions and abilities** marked not built in the table, each with the reason `scripts/coverage.py` gives: the newest keywords, those the language can write and that wait on a keyword entry, a card, and a scenario, and those that wait on an engine primitive the language lacks.
3. **Rolling a die** (706), which needs an effect that rolls a die and reads the result.
4. **Limited range of influence, what is left** (801): abilities trigger whatever range their event happens in (801.7); Auras, Equipment, and Fortifications may be attached outside it (801.8, 801.9); and winning, draws, and loops are the whole game's (801.14 to 801.16).
5. **Outside the rules**: a second goldfish policy (the pilot is the only one, and the opponent does nothing), a log of each run's games (`experiment.json` has the field and it is empty; a playtest's log is its state), a learned policy, a search that keeps what it learned between decisions or plays out with anything better than random choices, reading a catalog release as it is published (the catalog is one JSON file in the shape of the core's fixtures, which may name the release it was read from; a behaviours release is read as published, and its digest is the SHA-256 of its files' digests), and the commit in a run record unless the build sets `RIFFLE_COMMIT`. The engine does give each seat a view of what it can see and a sample of whole games that fit that view; the sample forgets what a seat learned earlier and can no longer see.
6. **Flesh and Blood's other rules.** Every section of its table is built and tested, but not every subrule: set-metatypes (2.6.6), which wait on the formats naming the sets they allow; the stages of continuous effects that Magic's layers order differently, a colour strip changed with the name and text before the types and supertypes after them (6.3.2), the multiply and divide substages (6.3.3), which no effect in the language makes, and ties between timestamps ordered by the turn-player (6.3.4b); and outcome-replacement effects (6.4.11, 6.5.7), which no effect in the language makes either. A macro enters a game only from a scenario's setup, since no format's rules give one. Of double-faced cards only flip-cards are played, an invocation or construct entering with its back-face active; twin-cards and transcend-cards are not. A split-card's name outside the stack is its first side's, not both. A hero's marked condition is kept as a `marked` counter on the hero, removed by a hit from an opponent's source. Allies are attackable, are dealt damage marked on them, are cleared when their life total is zero, and have it reset in the end phase. Its behaviours are written by hand, since no parser reads its rules text. Two things are played differently from the rules: with several opponents, an attack's target is chosen as the attack begins its Attack Step rather than as it is played, and an attack played while the chain is open waits in the arena rather than on the stack. The formats in `curation/formats/fab/` are for two players, so a three- or four-player game is played by the environment and the property tests but checked against no format. Building the game moved what was Magic's in the engine into `Rules`: when a card may be played, what it costs in action points, what stays in play, how the top of the stack resolves, which zones are played from as a hand, and where a game can be played on from; pitching as a way to pay; the policies, the behaviours library, and the goldfish setup; and how a game is dealt, set up as a goldfish game, started, and played on and out (`deal`, `goldfish`, `start`, `play`, and `play_out`), so that the runner, the environment, and the bindings play either game by its code.

## Speed

Measured on an Apple M4 Max (10 performance cores and 4 efficiency cores), release build, three runs or more each. The draws row was measured on 3 December 2026. The goldfish rows were measured on 7 December 2026, the engine before and after the latest changes run by turns under the same load, since another build was using the machine.

| Run | One thread | 14 threads |
| --- | --- | --- |
| `draws` example with 20 million games, measured for `stage1`: a 60-card deck shuffled, 7 cards and 5 draws counted in two groups, up to four mulligan looks | 4.1 to 4.2 million games a second | 33 to 42 million games a second |
| `goldfish` example, 20,000 games of a 60-card deck played for 10 turns: games played, start-up and estimates left out, before the latest changes | 2,840 to 2,879 games a second | 13,241 to 14,140 games a second |
| The same, after them | 3,498 to 3,533 games a second | 17,411 to 18,003 games a second |

The latest changes made the goldfish run about 24 per cent faster on one thread, Magic's matchups about 60 per cent faster, and Flesh and Blood's goldfish run about 16 per cent faster, with byte-identical estimates. There were four:

- An action that may prove illegal keeps an undo copy that shares every object with the game and leaves out the history and what is known of objects that have left, instead of a copy of the whole game.
- The names of types, subtypes, supertypes, colours, keywords, and counters are interned and compared by address. The interner keeps every name for the life of the process; the names come only from behaviours and rules text, so there are only so many.
- Every check of what can be cast in one decision shares one list of the player's mana sources.
- Several allocations on the hot path are gone.

A sorted vector in place of a map for the characteristics worked out was tried and was about 3 per cent slower, so it was not kept. Moving each game's own state behind `Extension` and what the runner needs behind `Played` cost nothing measurable: on one thread Magic's goldfish median was 3,471 games a second against 3,476 before, and Flesh and Blood's goldfish mean 7,377 against 7,288. The primitives of the hardest cards were within noise as well.

Objects are kept in a vector indexed by their number, and an object that changes zones still becomes a new object with a new number. The characteristics of the objects on the battlefield and the stack are worked out again only after a change that something could read, and an object's own characteristics are kept with it until it changes. Working them out again is now about 18 per cent of a goldfish game's time, and doing it in place, one object at a time, is the next large step.

## Checks

```sh
python3 engine/scripts/write.py
cargo fmt -p riffle-engine -p riffle-engine-mtg -p riffle-engine-fab -p riffle-engine-runner -p riffle-engine-parser -p riffle-engine-testing -p riffle-engine-bindings --check
cargo test -p 'riffle-engine*'
cargo clippy -p 'riffle-engine*' --all-targets --features riffle-engine/schema -- -D warnings
cargo clippy -p riffle-engine-bindings --all-targets --features python,uniffi -- -D warnings
cargo clippy -p riffle-engine-bindings --features wasm --target wasm32-unknown-unknown --lib -- -D warnings
cargo build -p riffle-engine -p riffle-engine-mtg -p riffle-engine-fab -p riffle-engine-runner -p riffle-engine-parser --target wasm32-unknown-unknown
engine/bindings/generate
node --test engine/bindings/wasm/tests/
uv run python -m pytest engine/scripts/test_release.py --no-cov
uv run ruff check engine
uv run ruff format --check engine
cargo test --release -p riffle-engine-runner --test experiments -- --ignored
cargo test --release -p riffle-engine-fab --test games -- --ignored
```

The last two run the strength tests of the search policies, for Magic and for Flesh and Blood, which are slow in a debug build. Magic's plays `ismcts` against `search` in 40 games of each of three mirror matches at 32 playouts a decision; `RIFFLE_STRENGTH_GAMES` and `RIFFLE_STRENGTH_PLAYOUTS` change the games and the playouts, and `RIFFLE_STRENGTH_PART` numbers one part of a run split over several machines, as the weekly run is: it plays games of its own and leaves the verdict to `strength.yml`.

`write.py` must leave the release and this README unchanged; a change means a table was edited without writing its files. The contract schemas are written from the engine's types, and a test fails when a committed one differs: `RIFFLE_WRITE_SCHEMA=1 cargo test -p riffle-engine-runner --test schemas` writes the behaviour, experiment, and observation schemas again after a change to the types behind them.

A toy game in `crates/engine/tests/toy.rs` is played from `Rules` alone, with a zone (ashes) and a resource (ember) of its own, so a change that assumes Magic fails there. `docs/how-to/add-a-game.md` lists every place a game is named.

## Licence

The engine is free software under the GNU Affero General Public License, version 3 or any later version ([LICENSE](../LICENSE)). [COPYING.stores](../COPYING.stores) adds the permission, under section 7 of that licence, to distribute it through Apple's App Store and Google Play inside the apps.
