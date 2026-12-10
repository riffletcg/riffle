# Datasheet: behaviours

## Motivation

- **Why was it made?** So that a card game can be played from data: each card's rules written once in the engine's behaviour language, with the tests that show it plays as its rules say, for the engine and anyone else who plays or simulates games.
- **Who made it?** Brandon M. Keltz.
- **What does it not try to be?** A rules authority or a complete rules engine: it covers the part of each game's rules the engine plays, which the engine's README lists rule by rule.

## Composition

- **What do the rows represent?** One row an item: where its behaviour came from (`parsed`, `hand-written`, or `needs_engine_change`), how far it is trusted (`written`, `executes`, or `tested`), the language version it is written in, the parser that wrote it and the lines of its text it did not read, the scenarios that test it, and the whole document as canonical JSON. Each item's document is also published on its own, under `behaviours/<item>.json`.
- **Is it a sample or the whole?** A subset: the cards written by hand and those the parser reads in full. Each release's coverage gives, for each game, the share of its items at or above each status.
- **What is missing, and why?** A card the engine cannot play yet, or the parser cannot wholly read, has no row; the parser does not read cards of more than one face, and Flesh and Blood's behaviours are all written by hand.
- **Is it self-contained?** Each release names the catalog release it was built from, by version and the SHA-256 of its manifest; an item id is that release's.
- **Restrictions from third parties.** As the catalog's, for the names and printed values a behaviour carries.
- **Does it contain data about people?** None.
- **Relations between tables.** The one table's key is `item_id`, which points at the key of the catalog's `items` in the release it names.

## Collection process

- **How was each row obtained?** Written by hand in `engine/behaviours/<game>/`, or by the engine's parser from the catalog's faces, then matched to the catalog release's items by name (and for Flesh and Blood by name and pitch) by `engine/scripts/release.py`, inside the build image.
- **Under what terms?** The catalog release's; nothing else is read.

## Preprocessing

- **What was done to the raw data?** A behaviour is marked `tested` exactly when a scenario uses it, and a release whose manifest's statuses are not its documents' is refused.
- **Is the raw data available?** The hand-written documents and their scenarios are in the repository under `engine/behaviours/`.

## Uses

- **What should it not be used for?** Rulings: the publishers' documents are authoritative.
- **What could go wrong?** A behaviour below `tested` may play a card differently from its rules; a run asks for `tested` unless it says otherwise, and refuses a behaviours release paired with a catalog release other than the one it names.

## Maintenance

- **How are errors reported and fixed?** Through the contact in the release; a fix is a corrected behaviour or a new scenario, released with the next version, which names this one as its predecessor.
