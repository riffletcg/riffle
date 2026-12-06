# Riffle's rules engine

The engine plays card games from data. A card's rules are written in a behaviour language, an interpreter executes them, and a runner plays many seeded games in parallel and reports what happened with an interval on every number.

This folder holds the roadmap rows `stage1`, `proof-behaviour`, `stage2`, `drafting`, `stage3` and `stage4` for Magic and for Flesh and Blood (the rules of each game, a search policy for each, and an interface that plays either game one decision at a time), `forge`, the tooling of `proof-parser`, and the engine's halves of `behaviours` and `playtest`. It plays a large part of Magic's comprehensive rules and of Flesh and Blood's, not all of either: the tables under "Rule coverage" say, rule by rule, what is built and tested, and "What is not built" lists the rest in the order real games need it.

## What is here

| Path | What it is |
| --- | --- |
| `crates/engine` | `riffle-engine`: the state of a game, the behaviour language, the interpreter, priority, the stack, paying costs, a behaviours release in memory, the goldfish setup, and the environment that plays a game one decision at a time. It knows what card games share and nothing of any one game; each game gives it its rules through `Rules`, a table of hooks. |
| `crates/engine/src/policy.rs` | The policies that play whole games of any game: `random` and `search`, version 1 each. |
| `crates/games/mtg` | `riffle-engine-mtg`: the part of the rules that is Magic's own (how a game starts, the mulligan, the turn, combat, the keywords, state-based actions, the Commander variant), the goldfish pilot, and the scenario runner. |
| `crates/games/fab` | `riffle-engine-fab`: the part of the rules that is Flesh and Blood's own (how a game starts with each hero's weapons and equipment in their zones, the start, action, and end phases, the combat chain with its queue of attacks, action points and go again, the hero's life and intellect, the arsenal, the keywords, the formats' deck rules), the goldfish pilot `strike`, and the scenario runner. |
| `crates/engine/src/environment.rs` | A game of either game played one decision at a time over plain data, `reset` and `step`, for a person's playtest and a learner. `riffle-engine-mtg` keeps its own `environment` with Magic's rules filled in. |
| `crates/runner` | `riffle-engine-runner`: experiments, a list's coverage, and the comparison with Forge. The library runs one from text; the program `riffle-experiment` runs one from files. |
| `crates/parser` | `riffle-engine-parser`: writes behaviours from a card's Oracle text, and the program `riffle-parse`, which measures how much of a set it reads. |
| `bindings` | `riffle-engine-bindings`: the engine for the browser, five functions over JSON text, built to WebAssembly as the npm package `riffle-engine` by `bindings/generate`. |
| `behaviours/mtg` | A behaviours release's source: 325 hand-written cards, a manifest, and the 284 scenarios that test them. |
| `behaviours/fab` | The same for Flesh and Blood: 35 hand-written cards, the first nine those of the catalog fixture and the rest made up to show a rule, and the 32 scenarios that test them. |
| `scripts` | The tables the cards and scenarios are written from; `write.py`, which writes every file of the release, the catalog fixture, and this README's coverage table from them; and `release.py`, which makes a behaviours release of either game for a published catalog release. No job runs them; run `python3 engine/scripts/write.py` from the repository's root after changing a table. |
| `contracts` | The schema of a behaviour document, the schema of an experiment definition, example experiments with their lists and a format document, the Forge matchups, and the stand-in catalogs the examples and tests read, `fixtures/mtg.json` and `fixtures/fab.json`. |

Every crate builds for `wasm32-unknown-unknown`, and `bindings` is the binding to the browser. There is no binding to Python, Swift, or Kotlin yet.

## Running an experiment

```sh
cargo run --release -p riffle-engine-runner -- run engine/contracts/examples/draws.json --out /tmp/draws
cargo run --release -p riffle-engine-runner -- run engine/contracts/examples/goldfish.json --out /tmp/goldfish
cargo run --release -p riffle-engine-runner -- run engine/contracts/examples/sealed.json --out /tmp/sealed
cargo run --release -p riffle-engine-runner -- run engine/contracts/examples/draft.json --out /tmp/draft
cargo run --release -p riffle-engine-runner -- run engine/contracts/examples/matchup.json --out /tmp/matchup
cargo run --release -p riffle-engine-runner -- run engine/contracts/examples/fab-goldfish.json --out /tmp/fab-goldfish
cargo run --release -p riffle-engine-runner -- run engine/contracts/examples/fab-matchup.json --out /tmp/fab-matchup
```

`--threads <number>` sets the number of threads; the default is every core. The folder named by `--out` must be empty or not there. The program exits with 0 when the run's estimates agree with the exact values, 1 when they do not, and 2 when the run was refused. A refusal is printed as its code and values, such as `run.coverage_below items=[...] required_status="tested"`.

The behaviours folder a definition names is either the repository's, a `manifest.json` with the documents beside it, or a release the platform published, its release manifest with the documents in `behaviours/`. A catalog file may name the release it was read from by `dataset`, `version`, and `manifest_sha256`, as coverage's catalog does; the run then names the catalog so and refuses a release other than the definition's.

An experiment definition (`contracts/experiment.schema.json`) names a list, the releases to read it with, a seed, a number of games, and one of four kinds of run:

- **`draws`** (`stage1`): shuffle, draw an opening hand, and draw a card a turn, with no game played. For each named group of cards, given as a search expression in the core's search language, it estimates the chance of each count in the opening hand, the chance of at least each count seen by each turn, and, for a mulligan rule over one group, the chance of reaching and of keeping each look.
- **`goldfish`** (`stage2`): one seat plays the deck out for a number of turns against an opponent who does nothing. For each outcome asked about (an amount of damage dealt, a named card cast, a number of lands played) it estimates the share of games in which the outcome had happened by each turn, and the mean turn it first happened on among the games where it did.
- **`draft`** (`drafting`): a pod of seats opens packs from a format's pack recipe and keeps them (`sealed`) or drafts them (`draft`), with no game played. For each named group it estimates the chance that one pack holds exactly each count of the group, and the chance that each seat's pool holds at least each count asked for. "Drafting and sealed pools" below says how.
- **`matchup`** (`stage4`, `forge`): the list's deck against an opponent's list under the full rules, each seat played by a policy, the list's deck going first in the even-numbered games. It estimates the share of games each deck won, the share drawn or unfinished at the last turn, and the mean number of turns a game lasted. "Policies" below says what the policies do.

Paths in a definition are read from the folder the definition is in.

A definition's `game` is `mtg` or `fab`. Goldfish and matchup runs play both games; draws, sealed, and draft runs are Magic's. A Flesh and Blood list names its hero, weapons, and equipment in sections of their own, and they start the game in the arena rather than in the deck. Its goldfish pilot is `strike`, version 1, which takes no mulligan table, and a lands outcome is refused, since the game has no lands: `run.policy_unknown`, `run.mulligan_unsupported`, and `run.outcome_unsupported` say so, and `run.heroes_invalid` refuses a list without exactly one hero. The example `fab-goldfish.json` dealt 20 damage by turn 8 in all 2,000 games and cast Heavy Blow by turn 8 in 1,470 of them (0.08 s, release build); in `fab-matchup.json`, `search` with 16 playouts a decision won 18 of 24 games against `random`, lost 2, and drew 4 at the 40-turn limit, the games lasting 31.5 turns on average (16 s on 14 threads).

### What a run writes

A run folder holds one run and nothing else.

- `estimates.parquet`: one row for each estimate. The columns are `statistic`, `subject`, `turn`, `count`, `successes`, `value`, `n`, `unit`, `interval_low`, `interval_high`, `method`, `method_version`, `exact_numerator`, `exact_denominator`, `exact_value`, and `within`. The exact value is a fraction in lowest terms, as text, with its nearest double; `within` says whether it lies inside the interval, and is empty where there is no exact value.
- `experiment.json`: what the run was. It holds the definition and its SHA-256, the versions of the engine, the runner, and the generator, each seat with its list's SHA-256 and its policy, the releases read with their digests, the coverage the run had, the statistics convention, the outcome of the exact check, and the tables written with their digests.
- `ro-crate-metadata.json`: the run record, a Process Run Crate in canonical JSON, in the same shape the platform writes for its analyses. A run's id is the SHA-256 of this file, and the platform's reader verifies a folder against it.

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

- **Opening hand.** It keeps a hand when the lands in it are within the bounds its table gives for that look, and takes a mulligan otherwise. The table is in the definition; a look past the end of the table is kept.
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
- **Picks.** A pick is a decision put to the seat's policy through the same `Chooser` seam a game's decisions go through. A seat is shown only its own pool and the pack in its hand. Two policies exist: `random`, version 1, which picks uniformly from a random stream of its own so the cards dealt do not depend on how seats pick, and `first-of-groups`, version 1, which takes the first card of the first group, in a stated order of preference, that the pack holds, and otherwise the pack's first card.

The results follow the statistics convention above. A count has an exact value when it is one draw without replacement of a fixed number of cards from one sheet, which the core gives as a hypergeometric probability: a pack when no slot chooses between sheets and at most one of the sheets it draws from mixes the group with other cards; a sealed pool under the same condition with no vouchers; and a drafted pool when every seat picks at random from one sheet with no vouchers, since seats that pick without looking deal the cards out evenly. A seat that picks by what the cards are takes cards out of the packs the others see, so no pool in that pod has an exact value. A slot that chooses between sheets, a group drawn from two sheets, or a voucher gives a mixture or a sum of draws that the core has no function for, and is not checked.

Packs opened each from a fresh set of full sheets with weights on single items, as a printed product's are, are not built.

## Policies

A seat in a `matchup` or a playtest is played by a policy, by name and version. The policies are the engine's, not a game's: a game says through `Rules` where a copy of its game can be played on from, and how. Each draws its random numbers from a stream of its own for each decision, found from the run's seed, its seat, and how many decisions it has made, so a game played straight through and the same game replayed from its log of choices play alike.

- **`random`**, version 1: any option, each equally likely.
- **`search`**, version 1: each option is tried in many games that fit what the seat sees, played out at random, and the option that wins most is taken. A game that fits what the seat sees is the game with every card the seat cannot see dealt again at random, so the search reads nothing hidden. A game can be played on from a copy only where a seat was asked at priority, so the search keeps the last such copy and the seat's answers since, and each playout gives those answers again before it tries an option. The budget is a number of playouts for each decision, never a time, spent by sequential halving (Karnin, Koren, and Somekh, "Almost Optimal Exploration in Multi-Armed Bandits", 2013): each round every option still in play gets an equal share and the half that won less goes out. A win counts 2, a draw or an unfinished game 1, and a loss 0, so every build chooses alike. A decision before the first priority, such as a mulligan, takes the first option.

With 8 playouts a decision, `search` won 22 of 24 games of the red-green example against a seat that chose at random (95 % interval 0.74 to 0.98), and with 32 it won all 40 games of `contracts/examples/matchup.json` (104 s on 14 threads, release build). A game asks about 110 decisions at priority, and a playout takes about 8 ms, so a run of `search` against `search` costs minutes for each hundred games.

In Flesh and Blood, with 16 playouts a decision each played out for up to 60 turns, `search` won 20 of 24 games against a seat that chose at random, both playing a 40-card deck for a hero with 20 life (21.5 s, release build). With heroes of 40 life most random playouts do not finish in 60 turns, and the search learns little from them.

## Playing one decision at a time

`crates/engine/src/environment.rs` plays a game of either game one decision at a time over plain data. The state of a game in progress is the seed, the table it was set up with (the game, `mtg` unless said; each seat's deck by item, the behaviours, the turns, and who plays each seat: a person, `random`, or `search` with its playouts), and the index of every option chosen so far: its log of choices. `reset(seed, table)` deals a game and plays it until a person must decide; `step(state, action)` gives that person's answer and plays on until a person must decide again or the game ends. Each replays the log from the start, which the engine's determinism makes exact, so the state is small, can be saved or sent anywhere, and holds nothing a seat may not see but the seed. What each returns is the new state, the decision put to the person with its options named, the game as that person's seat sees it, the turn, whether the game is over, its winner, and the log. A wrong answer is refused with a code: `engine.state_invalid`, `engine.setup_invalid`, `engine.behaviour_invalid`, `engine.no_behaviour`, `engine.action_invalid`, or `engine.game_over`.

## The engine in the browser

`bindings` exports five functions, each taking and giving JSON text. An answer that could not be given has a `problems` list holding each problem as a stable code and the values its message takes, for the page to word in its own language; any other answer has an empty `problems` list.

| Function | What it gives |
| --- | --- |
| `version()` | The versions of the engine, the runner, the behaviour language, the environment, and the experiment schema, the policies with their versions, and the games it plays. |
| `coverage(list, catalog_release, behaviours_manifest)` | For each line of the list, its item in the catalog release and its behaviour's status in the manifest, the lowest status, and whether the list can be played. The behaviours are the engine's manifest, or a release as `run` takes one with the documents of the list's items, either game's as the manifest names it. A release built from another catalog release is refused with `engine.release_mismatch`. |
| `run(definition, inputs)` | The same run the native runner makes, from the definition and its inputs (the list, the catalog, the behaviours, and an opponent's list), as the rows and `experiment.json`'s content. The catalog names its release as coverage does, by `dataset`, `version`, and `manifest_sha256` beside its names, products, and rows, and the run names it so; a catalog that names none is known by its text's SHA-256. The behaviours are a published release, as `release` (the platform's release manifest) and `documents` keyed by their paths, `behaviours/<item>.json`, holding any of its items; or the repository's, as `manifest` and `documents`. A refusal is `engine.definition_invalid` or `engine.run_refused`, whose `reason` is the problem that refused it, a code such as `definition.games_invalid` or `run.coverage_below` with its values. |
| `reset(seed, setup)` and `step(state, action)` | A game one decision at a time, as above. A setup's `game` names the game, Magic's unless said; a state carries its game. |

`bindings/generate` builds the package into `bindings/wasm/pkg` (about 2 MB of WebAssembly). The goldfish and draws examples give answers byte-identical to the native build's: `bindings/tests/golden.json` holds their SHA-256, the Rust test `bindings` checks the native build against it, and `node --test bindings/wasm/tests/` checks the WebAssembly build.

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

- **The game and the turn.** Two to four players, free-for-all with attacks on several players, the limited range of influence option for what is targeted, attacked, and affected, and the Commander variant. Mulligans by the current rule, every step and phase with its turn-based actions, priority, the stack, one land a turn, a mana pool that empties between steps, cleanup with discarding and a second cleanup step when something happens in the first, and a player leaving a game that goes on, what was attacking them leaving combat.
- **Casting and costs.** X, hybrid, monocoloured hybrid, Phyrexian, and snow mana; every kind of cost the language has (tapping and untapping, sacrificing, paying life, discarding, exiling, tapping other permanents, returning a permanent, removing and putting counters, loyalty); additional and alternative costs; casting a card without paying its mana cost, or for an alternative cost, as an effect resolves, from whatever zone it is in, which cascade, discover, madness, and suspend use; increases and reductions; and the total cost locked in before mana abilities are activated to pay it. Mana that a triggered mana ability would add as a permanent is tapped for mana counts towards what can be paid, whatever kind and amount it adds. Convoke, improvise, and delve pay part of a spell's cost by tapping creatures or artifacts and exiling cards from the graveyard, in the check of what can be cast and in the payment, and pay generic mana or, for convoke, mana of a creature's colour, never a {C} symbol; the mana spent on a spell is recorded by colour, which sunburst and converge count. A cost that cannot be paid makes the action unavailable.
- **Special actions and casting later.** Turning a face-down permanent face up, foretelling, plotting, suspending a card, and putting a revealed companion into the hand are special actions that do not use the stack. A player may reveal a companion from the sideboard, a zone outside the game, before the game begins when every card of the starting deck meets its condition. A split card with fuse may be cast from the hand as both halves. Replicate is an additional cost paid any number of times, each payment a copy. A card exiled by foretell or plot carries leave to be cast from exile for the named cost from the next turn on, as sorceries for plot; a suspended card loses a time counter at each of its owner's upkeeps and may be cast without paying its mana cost when the last is removed, and has haste until its owner first loses control of it; a card discarded with madness is exiled and may be cast for its madness cost as the madness ability resolves.
- **Face-down spells and permanents.** Morph, megamorph, and disguise cast a card face down for {3}; manifest and cloak put the top card of a library onto the battlefield face down, and manifest dread one of the top two, the other going to the graveyard. A face-down spell or permanent is a nameless 2/2 creature with no other characteristics, ward {2} when cloaked or disguised, its copiable values are those, and it is hidden from every seat but its controller's and owner's, as a sample deals it again. It is turned face up for its morph or disguise cost, with a +1/+1 counter for megamorph, or, manifested or cloaked, for its mana cost when it is a creature card.
- **Abilities and effects.** Triggered abilities in the order the active player's go first and each player orders their own, delayed and mana triggers, triggered abilities that work from exile, the command zone, or a graveyard where they say so, emblems, the monarch (passed to the active player, or the next, when the monarch leaves the game), the initiative and the dungeon Undercity, whose venture marker moves room by room until the dungeon is completed, day and night, goad, linked abilities kept apart by name, modal spells, continuous effects in layers with timestamps and dependency, text-changing effects, copies with exceptions, replacement and prevention effects over damage, tokens, zone moves (entering included), draws, life gain, counters (the counters a permanent enters with for its printed loyalty, defense, or first lore counter among them), destruction, untapping, and steps, with the affected player choosing their order after a spell's or ability's own replacement of its effects, each applied once to an event.
- **Combat.** Attacking players, planeswalkers, and battles, goaded creatures attacking as they must, blockers, several blockers with the damage divided as the attacker's controller chooses, a first-strike damage step, and the combat keywords.
- **State-based actions.** Every one of 704.5 and 704.6 that concerns a built rule, all performed at once and checked again until none applies, and never while a spell is resolving.
- **Card types.** Planeswalkers and loyalty, battles and their protectors, a Siege staying while its ability for its last defense counter waits and then cast transformed, Classes and their levels, meld pairs, daybound and nightbound cards, Sagas, Auras (cast and put onto the battlefield), Equipment, Fortifications, transforming and modal double-faced cards, flip, split, adventurer, and leveler cards, tokens, and copies of spells.
- **Keywords.** The 108 keyword actions and abilities the coverage table marks built, each either read by the Magic crate where it matters or written out as abilities in the language.

Flesh and Blood's rules are played as its comprehensive rules give them, as far as its coverage table says, for two to four players:

- **The game and the turn.** Each hero starts in the arena with its weapons and equipment, at most one equipment in each of the head, chest, arms, and legs zones and two weapon zones' worth of weapons, a two-handed weapon filling both; what does not fit stays out of the game, each player's life is the hero's, and each player draws up to the hero's intellect. A turn is a start phase in which what triggers resolves with no player getting priority, an action phase, and an end phase: the turn-player may put a card from hand into an empty arsenal, each player puts the cards they pitched on the bottom of their deck in the order they choose, the turn-player's permanents untap, action and resource points are lost, and the turn-player draws up to intellect (every player on the first turn).
- **Playing cards.** The turn-player has one action point in the action phase; an action card or an action ability costs one. A cost is paid with resource points, and a card is pitched from hand for its pitch value only while what the player has cannot pay; a card cannot be pitched to pay for itself. Go again gives an action point as the card resolves, or as an attack's Resolution Step begins. Instants are played at any priority, and so is an attack that may be played as an instant, for no action point; attack reactions are played by the attacking player and defense reactions by the defending player in the Reaction Step. Cards in the arsenal are played as from hand.
- **The combat chain.** An attack resolves onto the chain, and the Layer, Attack, Defend, Reaction, Damage, and Resolution Steps follow, the chain closing when no further attack is made. An attack played while the chain is open waits in a queue in the arena and becomes the next chain link's attack once the current link resolves. With more than one opponent, the attacking player chooses the hero it attacks. The defending player defends with cards from hand and equipment; dominate allows one card from hand, and overpower one action card. A card defends for its defense as modified, by a counter or an effect. Damage is the attack's power less the total defense, dealt to the defending hero, and piercing adds power when equipment defends. Intimidate banishes a random card of the defending hero's hand face down until the end phase; combo gives its bonus when the named attack was the chain's last; arcane barrier lets a player pay resource points to prevent arcane damage. A weapon attacks through its once-a-turn action ability. When the chain closes, battleworn and temper put a -1 defense counter on the equipment that defended, temper and blade break destroy it, temper only once it has no defense left, equipment stays in the arena, and every other card goes to its owner's graveyard.
- **Counters.** A counter such as "+1 power" or "-1 defense" changes the property it names.
- **Ending the game.** A player whose hero has no life, or who has no hero, loses; when every player would, the game is a draw. With three or four players, the game goes on among the rest.
- **Decks.** `crates/games/fab/src/deck.rs` checks a deck against Classic Constructed, Blitz, Commoner, and Living Legend as the documents in `curation/formats/fab/` state them: the hero's age, the deck's size, weapons and equipment beside the deck rather than in it, cards of the hero's classes and talents or generic, a card with a hero's specialization only for that hero, and copies by name and pitch, one of a legendary card. Banned and restricted lists are the catalog's.

The engine's names are Magic's where the two games share a thing: the deck is the library, the arena the battlefield, the banished zone exile, and resource points colourless mana. A Flesh and Blood goldfish game is the pilot `strike`, version 1, against a hero that does nothing: at its own priority it plays the card or ability that scores best (go again first, then an attack, then power), pitches the card worth most, targets an opponent, and puts its strongest card into the arsenal. Over 2,000 games of a 40-card deck for Aria it dealt 41 damage a game in 8 turns on average, and dealt 40 by turn 8 in 1,847.

Where the rules leave a game unable to end (a loop no player can stop), the engine bounds it: a player acts at most `ACTION_LIMIT` times in a step, at most `RESOLUTION_LIMIT` objects resolve with no player acting, and X is at most `X_LIMIT`. A game that reaches a bound is a draw. An action that proves illegal is undone and counts as a pass.

## The behaviour language

A behaviour is the values an item is printed with and a list of abilities. An ability is a tree: what it costs, what it targets, when it triggers, and what it does, each part written with the same few selectors, filters, and amounts. `contracts/behaviours/behaviour.schema.json` is the grammar; the types in `crates/engine/src/language.rs` are the same grammar for Rust, and a test holds the two to the same documents. The language is at version 0.2.0. Every change since 0.1.0 added a type, a variant, or an optional field, so every 0.1.0 document still reads once its version is raised.

A behaviour document carries the behaviour, where it came from (`parsed`, `hand-written`, or `needs_engine_change`), and how far it is trusted: `written`, `executes`, or `tested`. A run refuses a list with an item that has no behaviour. It also refuses a list with an item below the status the definition asks for, `tested` unless said, unless the definition allows a partial run, and a partial run names those items in its result. A behaviours release names the catalog release it was built from, and a run refuses the pair when they do not match. A run also refuses a release whose manifest's statuses are not its documents'.

Card names and types are in the documents because the tests need them. No rules text is.

### The scenarios

`behaviours/fab/scenarios` holds 32 Flesh and Blood scenarios, written from `scripts/fab.py` and run by `cargo test -p riffle-engine-fab --test scenarios`; each cites the numbers of the comprehensive rules it shows. `behaviours/mtg/scenarios` holds 284 scenarios, written from seven tables in `scripts/`: `proof` (17, the first proof of the language), `language` (63, costs and the parts of the language the proof could not express), `combat` (56, combat, state-based actions, and turn-based actions), `permanents` (43, card types and zones), `keywords` (71), `multiplayer` (14, games of three and four, the range of influence, goad, the monarch, and the initiative), and `casting` (20, casting from exile and at other times, from the sideboard, and fused, face-down cards, and paying with other things). Each sets up a game, takes steps, and states the game it expects, with the numbers of the rules it shows; where a rule is easy to get subtly wrong, the scenario is written so that the wrong reading fails. `cargo test -p riffle-engine-mtg --test scenarios -- --nocapture` prints a line for each.

A behaviour is marked `tested` exactly when a scenario that exists uses it, and a test fails if the two disagree.

### Properties over random games

`crates/games/mtg/tests/properties.rs` plays whole games of two, three, and four players, half of them Commander games, with decks drawn at random from every behaviour in the release and every choice made at random among the options the engine offers. `PROPTEST_CASES` sets the number of games; the default runs in about ten seconds in a debug build. Each property is a test:

- `zones_conserve_cards`: at every decision every card is in exactly one zone, or out of the game with the player who owned it, no token, copy of a spell, or ability is counted as a card, and what is left of the stack keeps its order.
- `a_seeded_game_replays_identically`: the same seed and decks give the same decisions, options, choices, history, and final state.
- `every_game_ends_within_its_bounds`: no game panics, every game ends within 50,000 decisions, and a game that ends is won or drawn, with a draw recorded exactly when the game is drawn. The longest of 2,000 games took 258 decisions.
- `a_seat_sees_only_what_it_may`: at every decision the deciding seat's view is the same as in a copy of the game with the cards it cannot see dealt again.

`crates/games/fab/tests/properties.rs` checks the same four properties over Flesh and Blood games of two to four players with random heroes, weapons, equipment, and 40-card decks from the release, the hidden cards being the other player's hand and arsenal and the order of each deck, and also that every card on the combat chain is in the arena and no hero's life is below zero. The default 48 games take about three seconds in a debug build.

## Rule coverage

This table is written by `scripts/write.py` from the rule numbers the scenarios cite, so it changes only when the scenarios do. It lists the sections of the comprehensive rules (effective 6 November 2026) that the engine is concerned with and every keyword action and keyword ability of 701 and 702 up to 702.80, with the later ones most often printed. A rule is **built and tested** when a passing scenario cites it or one of its subrules; the last column gives the numbers cited, and the mark does not claim every subrule. A rule is **built, untested** when the engine has it and no scenario cites it, and **not built** otherwise. Rules about play outside a game (deck construction, tournaments) and the casual variants other than free-for-all and Commander are left out.

<!-- coverage: start -->
Of 257 rules: 182 built and tested; 24 built, untested; 51 not built.

#### 1. Game concepts

| Rule | Name | Status | Scenarios | Numbers cited |
| --- | --- | --- | --- | --- |
| 101 | Golden rules | built and tested | 3 | 101.4 |
| 102 | Players | built and tested | 1 | 102 |
| 103 | Starting the game | built and tested | 3 | 103.2b, 103.8, 103.8a |
| 104 | Ending the game | built and tested | 5 | 104.2a, 104.3, 104.3d, 104.4a, 104.4b |
| 105 | Colours | built, untested |  |  |
| 106 | Mana | built and tested | 1 | 106.3 |
| 107 | Numbers and symbols | built and tested | 9 | 107.3, 107.4c, 107.4e, 107.4f, 107.4h, 107.6 |
| 108 | Cards | built, untested |  |  |
| 109 | Objects | built, untested |  |  |
| 110 | Permanents | built and tested | 1 | 110.5 |
| 111 | Tokens | built and tested | 9 | 111, 111.1 |
| 112 | Spells | built, untested |  |  |
| 113 | Abilities | built and tested | 3 | 113.7a |
| 114 | Emblems | built and tested | 1 | 114.1, 114.2, 114.4 |
| 115 | Targets | built and tested | 3 | 115.1 |
| 116 | Special actions | built and tested | 5 | 116.2b, 116.2f, 116.2g, 116.2h, 116.2k |
| 117 | Timing and priority | built and tested | 1 | 117.1a |
| 118 | Costs | built and tested | 19 | 118.3, 118.7, 118.8, 118.9, 118.9c, 118.9d |
| 119 | Life | built and tested | 2 | 119.4 |
| 120 | Damage | built and tested | 8 | 120.3, 120.3c |
| 121 | Drawing a card | built and tested | 1 | 121 |
| 122 | Counters | built and tested | 4 | 122.3, 122.6 |

#### 2. Parts of a card

| Rule | Name | Status | Scenarios | Numbers cited |
| --- | --- | --- | --- | --- |
| 201 | Name | built, untested |  |  |
| 202 | Mana cost and colour | built and tested | 4 | 202.2, 202.3, 202.3e, 202.3f |
| 205 | Type line | built, untested |  |  |
| 208 | Power and toughness | built, untested |  |  |
| 209 | Loyalty | built and tested | 1 | 209 |
| 210 | Defense | built and tested | 1 | 210 |

#### 3. Card types

| Rule | Name | Status | Scenarios | Numbers cited |
| --- | --- | --- | --- | --- |
| 301 | Artifacts | built and tested | 6 | 301, 301.5, 301.5c, 301.6 |
| 302 | Creatures | built and tested | 4 | 302.6 |
| 303 | Enchantments | built and tested | 6 | 303.4a, 303.4c, 303.4e, 303.4f, 303.4g |
| 304 | Instants | built, untested |  |  |
| 305 | Lands | built and tested | 4 | 305.1, 305.2, 305.7 |
| 306 | Planeswalkers | built and tested | 5 | 306, 306.5b |
| 307 | Sorceries | built, untested |  |  |
| 308 | Kindreds | not built |  |  |
| 309 | Dungeons | built and tested | 2 | 309.2a, 309.3, 309.4a, 309.4c, 309.5a, 309.6, 309.7 |
| 310 | Battles | built and tested | 5 | 310, 310.12b, 310.7 |

#### 4. Zones

| Rule | Name | Status | Scenarios | Numbers cited |
| --- | --- | --- | --- | --- |
| 400 | General | built and tested | 7 | 400.11a, 400.7 |
| 401 | Library | built, untested |  |  |
| 402 | Hand | built, untested |  |  |
| 403 | Battlefield | built, untested |  |  |
| 404 | Graveyard | built, untested |  |  |
| 405 | Stack | built and tested | 3 | 405.5 |
| 406 | Exile | built and tested | 1 | 406.3 |
| 408 | Command | built and tested | 1 | 408 |

#### 5. Turn structure

| Rule | Name | Status | Scenarios | Numbers cited |
| --- | --- | --- | --- | --- |
| 500 | General | built and tested | 1 | 500.4 |
| 501 | Beginning phase | built, untested |  |  |
| 502 | Untap step | built and tested | 2 | 502.3 |
| 503 | Upkeep step | built and tested | 2 | 503 |
| 504 | Draw step | built and tested | 3 | 504.1 |
| 505 | Main phase | built, untested |  |  |
| 506 | Combat phase | built and tested | 4 | 506.4 |
| 507 | Beginning of combat step | built, untested |  |  |
| 508 | Declare attackers step | built and tested | 12 | 508.1, 508.1a, 508.1f, 508.3, 508.5 |
| 509 | Declare blockers step | built and tested | 8 | 509.1, 509.1h, 509.3 |
| 510 | Combat damage step | built and tested | 12 | 510.1, 510.1c, 510.2, 510.4 |
| 511 | End of combat step | built and tested | 1 | 511 |
| 512 | Ending phase | built, untested |  |  |
| 513 | End step | built and tested | 1 | 513 |
| 514 | Cleanup step | built and tested | 9 | 514.1, 514.2, 514.3a |

#### 6. Spells, abilities, and effects

| Rule | Name | Status | Scenarios | Numbers cited |
| --- | --- | --- | --- | --- |
| 601 | Casting spells | built and tested | 27 | 601.2, 601.2a, 601.2b, 601.2c, 601.2f, 601.2g, 601.2h |
| 602 | Activating activated abilities | built and tested | 7 | 602.2, 602.2b, 602.5a |
| 603 | Handling triggered abilities | built and tested | 22 | 603.10a, 603.2, 603.3, 603.3a, 603.3b, 603.4, 603.6a, 603.6c, 603.7, 603.7a, 603.7b |
| 604 | Handling static abilities | built and tested | 2 | 604.2, 604.3 |
| 605 | Mana abilities | built and tested | 6 | 605, 605.1b, 605.3a, 605.3b, 605.4a |
| 606 | Loyalty abilities | built and tested | 4 | 606, 606.3, 606.4 |
| 607 | Linked abilities | built and tested | 3 | 607.1, 607.2a |
| 608 | Resolving spells and abilities | built and tested | 6 | 608.2, 608.2b, 608.2c, 608.2h |
| 609 | Effects | built, untested |  |  |
| 610 | One-shot effects | built and tested | 1 | 610.3 |
| 611 | Continuous effects | built and tested | 2 | 611.2c, 611.3a |
| 612 | Text-changing effects | built and tested | 2 | 612.1 |
| 613 | Interaction of continuous effects | built and tested | 10 | 613.1b, 613.1c, 613.1d, 613.1f, 613.4a, 613.4b, 613.4c, 613.7, 613.8a, 613.8b |
| 614 | Replacement effects | built and tested | 22 | 614.10, 614.11, 614.12, 614.15, 614.1a, 614.1b, 614.1c, 614.5, 614.6, 614.8 |
| 615 | Prevention effects | built and tested | 3 | 615.1 |
| 616 | Interaction of replacement and prevention effects | built and tested | 5 | 616.1, 616.1e, 616.1f |

#### 7. Additional rules

| Rule | Name | Status | Scenarios | Numbers cited |
| --- | --- | --- | --- | --- |
| 700 | General | built and tested | 3 | 700, 700.2 |
| 703 | Turn-based actions | built, untested |  |  |
| 704 | State-based actions | built and tested | 51 | 704.3, 704.4, 704.5a, 704.5b, 704.5c, 704.5d, 704.5e, 704.5f, 704.5g, 704.5h, 704.5i, 704.5j, 704.5k, 704.5m, 704.5n, 704.5p, 704.5q, 704.5s, 704.5v, 704.6c, 704.6d |
| 705 | Flipping a coin | not built |  |  |
| 707 | Copying objects | built and tested | 13 | 707, 707.10, 707.2, 707.9, 707.9b |
| 708 | Face-down spells and permanents | built and tested | 3 | 708.2, 708.4, 708.8 |
| 709 | Split cards | built and tested | 1 | 709 |
| 710 | Flip cards | built and tested | 1 | 710 |
| 711 | Leveler cards | built and tested | 1 | 711 |
| 712 | Double-faced cards | built and tested | 5 | 712 |
| 713 | Meld cards | built and tested | 1 | 713.4, 713.5c, 713.8 |
| 715 | Saga cards | built and tested | 4 | 715, 715.2, 715.3, 715.4 |
| 716 | Adventurer cards | built and tested | 1 | 716 |
| 717 | Class cards | built and tested | 1 | 717.1, 717.2, 717.2a, 717.2d |
| 725 | Ending turns and phases | not built |  |  |
| 726 | The monarch | built and tested | 2 | 726.1, 726.2, 726.3, 726.4 |
| 727 | The initiative | built and tested | 1 | 727.1, 727.2, 727.3 |
| 732 | Day and night | built and tested | 1 | 732.1, 732.2a, 732.2b |
| 733 | Taking shortcuts | not built |  |  |
| 734 | Handling illegal actions | built, untested |  |  |

#### 8 and 9. Multiplayer rules and Commander

| Rule | Name | Status | Scenarios | Numbers cited |
| --- | --- | --- | --- | --- |
| 800 | General | built and tested | 6 | 800.4, 800.4a |
| 801 | Limited range of influence | built and tested | 1 | 801.10, 801.2, 801.2b, 801.4 |
| 802 | Attack multiple players | built and tested | 1 | 802 |
| 806 | Free-for-all | built and tested | 2 | 806 |
| 903 | Commander | built and tested | 4 | 903, 903.10a, 903.7, 903.8 |

#### 701. Keyword actions

| Rule | Name | Status | Scenarios | Numbers cited |
| --- | --- | --- | --- | --- |
| 701.2 | Activate | built, untested |  |  |
| 701.3 | Attach | built, untested |  |  |
| 701.4 | Behold | not built |  |  |
| 701.5 | Cast | built and tested | 1 | 701.5a |
| 701.6 | Counter | built and tested | 2 | 701.6a |
| 701.7 | Create | built and tested | 1 | 701.7a |
| 701.8 | Destroy | built and tested | 1 | 701.8a |
| 701.9 | Discard | built and tested | 3 | 701.9, 701.9a, 701.9b |
| 701.10 | Double | built and tested | 1 | 701.10 |
| 701.11 | Triple | not built |  |  |
| 701.12 | Exchange | not built |  |  |
| 701.13 | Exile | built and tested | 1 | 701.13a |
| 701.14 | Fight | built and tested | 1 | 701.14a, 701.14b |
| 701.15 | Goad | built and tested | 1 | 701.15a, 701.15b |
| 701.16 | Investigate | built and tested | 1 | 701.16a |
| 701.17 | Mill | built and tested | 1 | 701.17a |
| 701.18 | Play | built, untested |  |  |
| 701.19 | Regenerate | built and tested | 5 | 701.19 |
| 701.20 | Reveal | not built |  |  |
| 701.21 | Sacrifice | built and tested | 4 | 701.21, 701.21a |
| 701.22 | Scry | built and tested | 1 | 701.22a |
| 701.23 | Search | built and tested | 1 | 701.23 |
| 701.24 | Shuffle | built, untested |  |  |
| 701.25 | Surveil | built and tested | 1 | 701.25a |
| 701.26 | Tap and untap | built and tested | 1 | 701.26a, 701.26b |
| 701.27 | Transform | built and tested | 3 | 701.27 |
| 701.28 | Convert | not built |  |  |
| 701.29 | Fateseal | not built |  |  |
| 701.30 | Clash | not built |  |  |
| 701.34 | Proliferate | built and tested | 1 | 701.34a |
| 701.35 | Detain | not built |  |  |
| 701.36 | Populate | built and tested | 1 | 701.36a |
| 701.37 | Monstrosity | not built |  |  |
| 701.38 | Vote | not built |  |  |
| 701.39 | Bolster | built and tested | 1 | 701.39a |
| 701.40 | Manifest | built and tested | 1 | 701.40a, 701.40b |
| 701.41 | Support | not built |  |  |
| 701.42 | Meld | built and tested | 1 | 701.42a, 701.42b |
| 701.43 | Exert | not built |  |  |
| 701.44 | Explore | built and tested | 1 | 701.44a |
| 701.46 | Adapt | built and tested | 1 | 701.46a |
| 701.47 | Amass | built and tested | 1 | 701.47a |
| 701.48 | Learn | not built |  |  |
| 701.49 | Venture into the dungeon | built and tested | 2 | 701.49a, 701.49b |
| 701.50 | Connive | not built |  |  |
| 701.53 | Incubate | not built |  |  |
| 701.57 | Discover | built and tested | 1 | 701.57a |
| 701.58 | Cloak | built and tested | 1 | 701.58a |
| 701.59 | Collect evidence | not built |  |  |
| 701.60 | Suspect | not built |  |  |
| 701.61 | Forage | not built |  |  |
| 701.62 | Manifest dread | built and tested | 1 | 701.62a |
| 701.63 | Endure | not built |  |  |

#### 702. Keyword abilities

| Rule | Name | Status | Scenarios | Numbers cited |
| --- | --- | --- | --- | --- |
| 702.2 | Deathtouch | built and tested | 2 | 702.2, 702.2c |
| 702.3 | Defender | built and tested | 1 | 702.3 |
| 702.4 | Double strike | built and tested | 2 | 702.4 |
| 702.5 | Enchant | built and tested | 2 | 702.5a |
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
| 702.16 | Protection | built and tested | 4 | 702.16 |
| 702.17 | Reach | built and tested | 1 | 702.17 |
| 702.18 | Shroud | built and tested | 1 | 702.18a |
| 702.19 | Trample | built and tested | 4 | 702.19, 702.19b |
| 702.20 | Vigilance | built and tested | 1 | 702.20 |
| 702.21 | Ward | built and tested | 1 | 702.21 |
| 702.22 | Banding | not built |  |  |
| 702.23 | Rampage | built and tested | 1 | 702.23a |
| 702.24 | Cumulative upkeep | built and tested | 1 | 702.24a |
| 702.25 | Flanking | built and tested | 1 | 702.25a |
| 702.26 | Phasing | not built |  |  |
| 702.27 | Buyback | built and tested | 1 | 702.27a |
| 702.28 | Shadow | built and tested | 1 | 702.28b |
| 702.29 | Cycling | built and tested | 1 | 702.29a |
| 702.30 | Echo | not built |  |  |
| 702.31 | Horsemanship | built and tested | 1 | 702.31b |
| 702.32 | Fading | built and tested | 1 | 702.32a |
| 702.33 | Kicker | built and tested | 1 | 702.33a, 702.33d |
| 702.34 | Flashback | built and tested | 2 | 702.34a |
| 702.35 | Madness | built and tested | 2 | 702.35a |
| 702.36 | Fear | built and tested | 1 | 702.36b |
| 702.37 | Morph | built and tested | 2 | 702.37a, 702.37b |
| 702.38 | Amplify | not built |  |  |
| 702.39 | Provoke | not built |  |  |
| 702.40 | Storm | built and tested | 2 | 702.40a |
| 702.41 | Affinity | built and tested | 1 | 702.41a |
| 702.42 | Entwine | built and tested | 1 | 702.42a |
| 702.43 | Modular | built and tested | 1 | 702.43a |
| 702.44 | Sunburst | built and tested | 1 | 702.44a |
| 702.45 | Bushido | built and tested | 2 | 702.45a |
| 702.46 | Soulshift | not built |  |  |
| 702.47 | Splice | not built |  |  |
| 702.48 | Offering | not built |  |  |
| 702.49 | Ninjutsu | not built |  |  |
| 702.50 | Epic | not built |  |  |
| 702.51 | Convoke | built and tested | 2 | 702.51a |
| 702.52 | Dredge | built and tested | 2 | 702.52a, 702.52b |
| 702.53 | Transmute | not built |  |  |
| 702.54 | Bloodthirst | built and tested | 1 | 702.54a |
| 702.55 | Haunt | not built |  |  |
| 702.56 | Replicate | built and tested | 1 | 702.56a, 702.56b |
| 702.57 | Forecast | not built |  |  |
| 702.58 | Graft | built and tested | 1 | 702.58a |
| 702.59 | Recover | not built |  |  |
| 702.60 | Ripple | not built |  |  |
| 702.61 | Split second | built and tested | 2 | 702.61a, 702.61b |
| 702.62 | Suspend | built and tested | 2 | 702.62a, 702.62b |
| 702.63 | Vanishing | built and tested | 1 | 702.63a |
| 702.64 | Absorb | not built |  |  |
| 702.65 | Aura swap | not built |  |  |
| 702.66 | Delve | built and tested | 2 | 702.66a |
| 702.67 | Fortify | built and tested | 1 | 702.67a |
| 702.68 | Frenzy | not built |  |  |
| 702.69 | Gravestorm | not built |  |  |
| 702.70 | Poisonous | built and tested | 1 | 702.70a |
| 702.71 | Transfigure | not built |  |  |
| 702.72 | Champion | not built |  |  |
| 702.73 | Changeling | not built |  |  |
| 702.74 | Evoke | built and tested | 1 | 702.74a |
| 702.75 | Hideaway | not built |  |  |
| 702.76 | Prowl | not built |  |  |
| 702.77 | Reinforce | not built |  |  |
| 702.78 | Conspire | not built |  |  |
| 702.79 | Persist | built and tested | 3 | 702.79a |
| 702.80 | Wither | built and tested | 1 | 702.80a |
| 702.83 | Exalted | built and tested | 2 | 702.83a, 702.83b |
| 702.85 | Cascade | built and tested | 1 | 702.85a |
| 702.86 | Annihilator | built and tested | 1 | 702.86a |
| 702.90 | Infect | built and tested | 2 | 702.90b, 702.90c |
| 702.91 | Battle cry | built and tested | 1 | 702.91a |
| 702.93 | Undying | built and tested | 3 | 702.93a |
| 702.100 | Evolve | built and tested | 1 | 702.100a |
| 702.102 | Fuse | built and tested | 1 | 702.102a, 702.102c, 702.102d |
| 702.108 | Prowess | built and tested | 1 | 702.108a |
| 702.109 | Dash | not built |  |  |
| 702.111 | Menace | built and tested | 2 | 702.111 |
| 702.118 | Skulk | built and tested | 1 | 702.118b |
| 702.122 | Crew | built and tested | 1 | 702.122a |
| 702.126 | Improvise | built and tested | 1 | 702.126a |
| 702.130 | Afflict | built and tested | 2 | 702.130a |
| 702.135 | Afterlife | built and tested | 2 | 702.135a |
| 702.139 | Companion | built and tested | 1 | 702.139a |
| 702.143 | Foretell | built and tested | 1 | 702.143a |
| 702.145 | Daybound and nightbound | built and tested | 1 | 702.145a, 702.145c, 702.145d, 702.145f |
| 702.152 | Blitz | not built |  |  |
| 702.164 | Toxic | built and tested | 1 | 702.164 |
| 702.168 | Disguise | built and tested | 1 | 702.168a |
| 702.170 | Plot | built and tested | 1 | 702.170a |
<!-- coverage: end -->

### Flesh and Blood

This table is written the same way from the Flesh and Blood scenarios. It lists the sections of Flesh and Blood's comprehensive rules (as published at rules.fabtcg.com, read on 2 December 2026) and the keywords most often printed, with the same marks.

<!-- fab coverage: start -->
Of 114 rules: 62 built and tested; 37 built, untested; 15 not built.

#### 1. Game concepts

| Rule | Name | Status | Scenarios | Numbers cited |
| --- | --- | --- | --- | --- |
| 1.0 | General | built, untested |  |  |
| 1.1 | Players | built and tested | 1 | 1.1.5 |
| 1.2 | Objects | built, untested |  |  |
| 1.3 | Cards | built, untested |  |  |
| 1.4 | Attacks | built and tested | 2 | 1.4.3, 1.4.5 |
| 1.5 | Macros | not built |  |  |
| 1.6 | Layers | built, untested |  |  |
| 1.7 | Abilities | built, untested |  |  |
| 1.8 | Effects | built, untested |  |  |
| 1.9 | Events | built, untested |  |  |
| 1.10 | Game state | built and tested | 1 | 1.10.2a |
| 1.11 | Priority | built and tested | 1 | 1.11.3, 1.11.4a |
| 1.12 | Numbers and symbols | built, untested |  |  |
| 1.13 | Assets | built and tested | 3 | 1.13.2, 1.13.2a, 1.13.3, 1.13.3a |
| 1.14 | Costs | built and tested | 3 | 1.14.2b, 1.14.2d, 1.14.3, 1.14.3b |
| 1.15 | Counters | built and tested | 1 | 1.15.1, 1.15.2a |

#### 2. Object properties

| Rule | Name | Status | Scenarios | Numbers cited |
| --- | --- | --- | --- | --- |
| 2.1 | Color | not built |  |  |
| 2.2 | Cost | built, untested |  |  |
| 2.3 | Defense | built and tested | 2 | 2.3.1, 2.3.3 |
| 2.4 | Intellect | built and tested | 1 | 2.4.1 |
| 2.5 | Life | built and tested | 2 | 2.5.1, 2.5.3e, 2.5.3f |
| 2.6 | Metatype | not built |  |  |
| 2.7 | Name | built, untested |  |  |
| 2.8 | Pitch | built and tested | 1 | 2.8.1 |
| 2.9 | Power | built and tested | 2 | 2.9.1, 2.9.3 |
| 2.10 | Subtypes | built, untested |  |  |
| 2.11 | Supertypes | built, untested |  |  |
| 2.12 | Text box | not built |  |  |
| 2.13 | Traits | not built |  |  |
| 2.14 | Type box | built, untested |  |  |
| 2.15 | Types | built, untested |  |  |

#### 3. Zones

| Rule | Name | Status | Scenarios | Numbers cited |
| --- | --- | --- | --- | --- |
| 3.0 | General | built and tested | 2 | 3.0.2, 3.0.5a |
| 3.1 | Arena | not built |  |  |
| 3.2 | Arms | built and tested | 1 | 3.2.2 |
| 3.3 | Arsenal | built and tested | 2 | 3.3.1, 3.3.2, 3.3.4 |
| 3.4 | Banished | built, untested |  |  |
| 3.5 | Chest | built and tested | 1 | 3.5.2 |
| 3.6 | Combat chain | built and tested | 1 | 3.6.4 |
| 3.7 | Deck | built, untested |  |  |
| 3.8 | Graveyard | built, untested |  |  |
| 3.9 | Hand | built, untested |  |  |
| 3.10 | Head | built and tested | 1 | 3.10.2 |
| 3.11 | Hero | built and tested | 1 | 3.11.4 |
| 3.12 | Legs | built and tested | 1 | 3.12.2 |
| 3.13 | Permanent | built, untested |  |  |
| 3.14 | Pitch | built and tested | 1 | 3.14.1 |
| 3.15 | Stack | built and tested | 1 | 3.15.7 |
| 3.16 | Weapon | built and tested | 1 | 3.16.2a |

#### 4. Game structure

| Rule | Name | Status | Scenarios | Numbers cited |
| --- | --- | --- | --- | --- |
| 4.0 | General | not built |  |  |
| 4.1 | Starting a game | built and tested | 2 | 4.1.10, 4.1.2, 4.1.4a, 4.1.5, 4.1.8 |
| 4.2 | Start phase | built and tested | 1 | 4.2.1, 4.2.2, 4.2.3 |
| 4.3 | Action phase | built and tested | 2 | 4.3.2, 4.3.4 |
| 4.4 | End phase | built and tested | 3 | 4.4.2, 4.4.3b, 4.4.3c, 4.4.3d, 4.4.3e, 4.4.3f, 4.4.4 |
| 4.5 | Ending a game | built and tested | 3 | 4.5.1a, 4.5.2a, 4.5.3a, 4.5.4a |

#### 5. Layers, cards, and abilities

| Rule | Name | Status | Scenarios | Numbers cited |
| --- | --- | --- | --- | --- |
| 5.1 | Playing cards | built and tested | 5 | 5.1.1a, 5.1.2, 5.1.6b, 5.1.7, 5.1.7a |
| 5.2 | Activated abilities | built and tested | 1 | 5.2.1a |
| 5.3 | Resolution abilities and resolving layers | built and tested | 2 | 5.3.1a, 5.3.5 |
| 5.4 | Static abilities | built, untested |  |  |

#### 6. Effects

| Rule | Name | Status | Scenarios | Numbers cited |
| --- | --- | --- | --- | --- |
| 6.1 | Discrete effects | built, untested |  |  |
| 6.2 | Continuous effects | built and tested | 2 | 6.2.1 |
| 6.3 | Continuous effect interactions | not built |  |  |
| 6.4 | Replacement effects | built, untested |  |  |
| 6.5 | Replacement effect interactions | not built |  |  |
| 6.6 | Triggered effects | built, untested |  |  |

#### 7. Combat

| Rule | Name | Status | Scenarios | Numbers cited |
| --- | --- | --- | --- | --- |
| 7.0 | General | built and tested | 4 | 7.0.1a, 7.0.2a, 7.0.3a, 7.0.5a, 7.0.5e |
| 7.1 | Layer step | built and tested | 1 | 7.1.2a |
| 7.2 | Attack step | built and tested | 2 | 7.2.2a, 7.2.2b |
| 7.3 | Defend step | built and tested | 2 | 7.3.2a, 7.3.2b, 7.3.2d |
| 7.4 | Reaction step | built and tested | 3 | 7.4.2a, 7.4.2b, 7.4.2c, 7.4.2d |
| 7.5 | Damage step | built and tested | 1 | 7.5.2 |
| 7.6 | Resolution step | built and tested | 2 | 7.6.2, 7.6.3a, 7.6.3b |
| 7.7 | Close step | built and tested | 2 | 7.7.3, 7.7.5, 7.7.6 |

#### 8. Keywords

| Rule | Name | Status | Scenarios | Numbers cited |
| --- | --- | --- | --- | --- |
| 8.1.1 | Action | built and tested | 4 | 8.1.1a, 8.1.1b, 8.1.1c, 8.1.1d |
| 8.1.2 | Attack reaction | built and tested | 1 | 8.1.2a, 8.1.2b |
| 8.1.3 | Defense reaction | built and tested | 1 | 8.1.3a, 8.1.3b |
| 8.1.4 | Equipment | built and tested | 1 | 8.1.4b |
| 8.1.5 | Hero | built, untested |  |  |
| 8.1.6 | Instant | built and tested | 1 | 8.1.6a |
| 8.1.7 | Resource | built, untested |  |  |
| 8.1.8 | Token | built and tested | 1 | 8.1.8 |
| 8.1.9 | Weapon | built and tested | 1 | 8.1.9 |
| 8.2.3 | Attack | built and tested | 1 | 8.2.3b |
| 8.2.4 | Aura | built and tested | 1 | 8.2.4a |
| 8.2.5 | Item | built, untested |  |  |
| 8.2.8 | Ally | not built |  |  |
| 8.3.1 | Attack | built and tested | 1 | 8.3.1, 8.3.1a |
| 8.3.2 | Battleworn | built and tested | 1 | 8.3.2 |
| 8.3.3 | Blade break | built and tested | 1 | 8.3.3 |
| 8.3.4 | Dominate | built and tested | 1 | 8.3.4, 8.3.4a, 8.3.4b |
| 8.3.5 | Go again | built and tested | 2 | 8.3.5a, 8.3.5b |
| 8.3.6 | Legendary | built, untested |  |  |
| 8.3.7 | Specialization | built, untested |  |  |
| 8.3.8 | Arcane barrier | built and tested | 1 | 8.3.8 |
| 8.3.10 | Temper | built and tested | 1 | 8.3.10 |
| 8.3.22 | Overpower | built and tested | 1 | 8.3.22, 8.3.22a |
| 8.3.23 | Piercing | built and tested | 1 | 8.3.23 |
| 8.4.1 | Combo | built and tested | 1 | 8.4.1 |
| 8.5.1 | Banish | built, untested |  |  |
| 8.5.2 | Create | built and tested | 1 | 8.5.2 |
| 8.5.3 | Deal | built and tested | 1 | 8.5.3 |
| 8.5.4 | Destroy | built, untested |  |  |
| 8.5.5 | Discard | built, untested |  |  |
| 8.5.6 | Draw | built, untested |  |  |
| 8.5.7 | Gain | built, untested |  |  |
| 8.5.8 | Gets | built, untested |  |  |
| 8.5.10 | Intimidate | built and tested | 1 | 8.5.10, 8.5.10a |
| 8.5.15 | Put and return | built, untested |  |  |
| 8.5.19 | Search | built, untested |  |  |
| 8.5.20 | Shuffle | built, untested |  |  |
| 8.5.44 | Pitch | not built |  |  |

#### 9. Additional rules

| Rule | Name | Status | Scenarios | Numbers cited |
| --- | --- | --- | --- | --- |
| 9.1 | Double-faced cards | not built |  |  |
| 9.2 | Split-cards | not built |  |  |
| 9.3 | Marked | not built |  |  |
| 9.4 | Living Legend | not built |  |  |
<!-- fab coverage: end -->

## What is not built

In the order real games need it:

1. **Casting, what is left**: a split card's combined name, and casting a modal double-faced or split card's other half from anywhere but a hand. A list's sideboard is not dealt into the sideboard zone by the runner or the environment, so only a scenario reveals a companion, and a seat's view and sample neither show nor deal again another player's sideboard.
2. **Keyword actions and abilities** marked not built in the table, among them exchanging control (a player fixed as the effect begins), connive, changeling (the full list of creature types), echo, and the older keywords such as banding and phasing. Reveal and shuffle are performed, but no scenario can see them without a model of hidden information.
3. **Dungeons other than Undercity**, which the game's rules do not give, so a card that ventures into the dungeon can bring in only Undercity; coin flips and dice, choosing a card name, and ending the turn (725).
4. **Limited range of influence, what is left** (801): which players are within range is worked out at each moment rather than as each turn begins (801.2c); abilities trigger whatever range their event happens in (801.7); Auras, Equipment, and Fortifications may be attached outside it (801.8, 801.9); and winning, draws, and loops are the whole game's (801.14 to 801.16).
5. **Day and night, what is left**: an effect that makes it day or night other than daybound and nightbound; and the check of each untap step reads the spells cast by the player whose turn began last, which is the previous turn's active player unless a turn was taken out of order.
6. **Outside the rules**: a second goldfish policy (the pilot is the only one, and the opponent does nothing), a log of each run's games (`experiment.json` has the field and it is empty; a playtest's log is its state), a learned policy, a published observation contract and the PettingZoo interface a learner in Python would use (the step interface exists in Rust and the browser), bindings to Python, Swift, or Kotlin, a search that keeps what it learned between decisions or plays out with anything better than random choices, reading a catalog release as it is published (the catalog is one JSON file in the shape of the core's fixtures, which may name the release it was read from; a behaviours release is read as published, and its digest is the SHA-256 of its files' digests), and the commit in a run record unless the build sets `RIFFLE_COMMIT`. The engine does give each seat a view of what it can see and a sample of whole games that fit that view; the sample forgets what a seat learned earlier and can no longer see.
7. **Flesh and Blood's other rules**, marked not built in its table: macros, colour, metatypes, the text box, and traits as properties an effect reads; the arena as a zone of its own and the game structure's general rules; how continuous and replacement effects interact; allies; pitch as an effect; double-faced, split, and marked cards; Living Legend points; and the chi and meld cards of later sets. Legendary and specialization are deck rules: `tests/decks.rs` checks them, and no scenario can, so the table marks them built, untested. Its behaviours are written by hand, since no parser reads its rules text. Two things are played differently from the rules: with several opponents, an attack's target is chosen as the attack begins its Attack Step rather than as it is played, and an attack played while the chain is open waits in the arena rather than on the stack. The formats in `curation/formats/fab/` are for two players, so a three- or four-player game is played by the environment and the property tests but checked against no format. Building the game moved what was Magic's in the engine into `Rules`: when a card may be played, what it costs in action points, what stays in play, how the top of the stack resolves, which zones are played from as a hand, and where a game can be played on from; pitching as a way to pay; the policies, the behaviours library, and the goldfish setup; and how a game is dealt, set up as a goldfish game, started, and played on and out (`deal`, `goldfish`, `start`, `play`, and `play_out`), so that the runner, the environment, and the bindings play either game by its code.

## Speed

Measured on 3 December 2026 on an Apple M4 Max (10 performance cores and 4 efficiency cores), release build, three runs each; another build was using the machine, so the goldfish rows set the engine before and after the latest changes side by side, run by turns under the same load.

| Run | One thread | 14 threads |
| --- | --- | --- |
| `draws` example with 20 million games, measured for `stage1`: a 60-card deck shuffled, 7 cards and 5 draws counted in two groups, up to four mulligan looks | 4.1 to 4.2 million games a second | 33 to 42 million games a second |
| `goldfish` example, 20,000 games of a 60-card deck played for 10 turns: games played, start-up and estimates left out, before the latest changes | 3,343, 3,353, and 3,398 games a second | 16,480, 16,507, and 15,777 games a second |
| The same, after them | 3,160, 3,171, and 3,181 games a second | 14,778, 15,173, and 15,354 games a second |
| The same, whole run, before and after | 6.43 to 6.55 s, and 6.86 to 6.98 s | 1.30 to 1.36 s, and 1.39 to 1.44 s |

The estimates are byte-identical before and after. The latest changes did two things to speed. The objects whose abilities work from a graveyard, from exile, or from the command zone are counted as they move, so that when there are none, as in a goldfish game, finding what an event triggers and what replaces a draw looks at the battlefield alone; on its own this made the goldfish run about 2 per cent faster on one thread (3,452 to 3,474 against 3,333 to 3,396 games a second). The rules built since then cost more than that, spread over many small checks; the check of day and night alone is about 1 per cent. Together the engine is now about 6 per cent slower on one thread and about 7 per cent slower on 14.

The goldfish engine is about 2.7 times as fast as it was before these changes were made to it (1,421 and 6,601 games a second), with byte-identical results. Objects are kept in a vector indexed by their number, and an object that changes zones still becomes a new object with a new number. The characteristics of the objects on the battlefield and the stack are worked out again only after a change that something could read: each static ability's effect is examined once to see whether it reads the tapped status of objects, the mana values chosen for spells, or anything beyond the objects on the battlefield and the stack, and a change it cannot read keeps the characteristics worked out before. An object's own characteristics are kept with it until it changes.

What remains of a goldfish game's time is about a fifth in the allocator, a seventh in working out which cards in hand can be cast at each priority, a fifteenth in copying the game so an illegal action can be undone, and a tenth in working out characteristics again after a real change. Each next step is a redesign: one list of mana sources for every castability check, copy-on-write objects for the undo copy, characteristics updated in place one object at a time, and a faster allocator.

## Checks

```sh
python3 engine/scripts/write.py
cargo fmt -p riffle-engine -p riffle-engine-mtg -p riffle-engine-fab -p riffle-engine-runner -p riffle-engine-parser -p riffle-engine-bindings --check
cargo test -p riffle-engine -p riffle-engine-mtg -p riffle-engine-fab -p riffle-engine-runner -p riffle-engine-parser -p riffle-engine-bindings
cargo clippy -p riffle-engine -p riffle-engine-mtg -p riffle-engine-fab -p riffle-engine-runner -p riffle-engine-parser -p riffle-engine-bindings --all-targets -- -D warnings
cargo build -p riffle-engine -p riffle-engine-mtg -p riffle-engine-fab -p riffle-engine-runner -p riffle-engine-parser --target wasm32-unknown-unknown
engine/bindings/generate
node --test engine/bindings/wasm/tests/
uv run python -m pytest engine/scripts/test_release.py --no-cov
uv run ruff check engine/scripts
cargo test --release -p riffle-engine-runner --test experiments -- --ignored
cargo test --release -p riffle-engine-fab --test games -- --ignored
```

The last two run the `search` policy's strength tests, for Magic and for Flesh and Blood, which take about 25 and 20 seconds in a release build and too long in a debug one.

`write.py` must leave the release and this README unchanged; a change means a table was edited without writing its files. `RIFFLE_WRITE_SCHEMA=1 cargo test -p riffle-engine-mtg --test schema` writes the behaviour schema again from the language's types after a change to the grammar.
