# Datasheet: catalog

## Motivation

- **Why was it made?** So that anyone can name a card, a printing, a sealed product, or a set by one id that lasts, and find the ids every other source gives it, without building the matching again.
- **Who made it?** Brandon M. Keltz.
- **What does it not try to be?** A rules authority, an image host, or a price guide.

## Composition

- **What do the rows represent?** Each table's row is named in the release's datasheet, from the table's contract.
- **Is it a sample or the whole?** The whole of each game's catalog the sources publish: every card, printing, and sealed product, in every language and market they give. A game is covered once its file in `curation/games/` declares what is built for it.
- **What is missing, and why?** A value no source gives is empty, never zero. A table no source of a game fills is published empty, so every table is in every release.
- **Is it self-contained?** Image addresses point at the sources' own servers, which may move them; nothing else points outside the release.
- **Restrictions from third parties.** Card names, rules text, and other text are the publishers'. Each column says whose value it is in its `origin`, and the licence covers only Riffle's own contribution: the ids, the cross-source mappings, the structure, and the corrections.
- **Does it contain data about people?** Artists' names, as the publishers credit them. Nothing else.
- **Relations between tables.** Each table's key is in its schema file under `contracts/tables/`; an id column of one table points at the key of another.

## Collection process

- **How was each row obtained?** From the sources' published files, kept as captures and built by the code at the tag the release names.
- **Under what terms?** Each source's terms as recorded when it was read; the release's notices reproduce what each asks for.

## Preprocessing

- **What was done to the raw data?** Normalised into the tables; ids derived from each source's own id; aliases, exclusions, merges, and corrections applied from `curation/`.
- **Is the raw data available?** Not from Riffle: the captures are the sources' files, and each source publishes its own.

## Uses

- **What should it not be used for?** Rulings: the publishers' documents are authoritative. Anything a source's terms forbid.
- **What could go wrong?** An id a source changes is followed by Riffle's own, which does not change; an id two records claim is left out and counted until a person settles it.

## Maintenance

- **How are errors reported and fixed?** Through the contact in the release; a fix is a curation file, and the next version names this one as its predecessor.
