# Datasheet: players

## Motivation

- **Why was it made?** So that Riffle's service can show a player's handle beside their results where the source allows it, and can check that a person who claims a handle controls it. The public metagame dataset names every player only by a keyed pseudonym; this dataset holds the handle behind each pseudonym, for the service alone.
- **Who made it?** Brandon M. Keltz.
- **What does it not try to be?** A public directory of players, a record of anything about a player beyond the handle a source published, or a ranking of players.

## Composition

- **What do the rows represent?** Two tables. `players` has one row for each player a source names: the keyed pseudonym the metagame's tables carry (`player_id`), the source, the handle as the source published it, and `show_handle`, whether the handle may be shown. `player_sources` has one row for each source that names players: its `show_handle`; its `profile_url`, the address of a player's profile page on that source with `{handle}` where the handle goes, which is empty where the source has no page a player can edit; its `title`, the source's own name as it writes it, such as `Magic Online`; and its `games`, the ids of the games its results are of.
- **Is it a sample or the whole?** Every player the metagame's lists name, from the sources whose rows a release may hold.
- **What is missing, and why?** A source kept internal has no rows: Magic Online's results are kept internal until permission to publish them is on file, so none of its players are in a release. A build made without the pseudonym key gives no player an id and keeps no row.
- **Is it self-contained?** No. `player_id` is the pseudonym in the metagame dataset's `lists` of the same build, and means nothing without it.
- **Restrictions from third parties.** A handle is the source's data, published with its results under its own terms; each release's attributions name the source and the terms it is used under.
- **Does it contain data about people?** Yes. A handle is a name a person chose and published with their results at the source, and it is personal data wherever it points at a person. The dataset holds nothing else about anyone.
- **When is a handle shown?** Only where its source's definition in `curation/sources/` sets `show_handle = true`, which is false where the definition says nothing. It is set true only for a source that publishes self-chosen names with its results and whose terms allow showing them. Even then the service hides a handle its owner has claimed and hidden, or that staff have hidden.
- **How does a person ask to be removed?** A Riffle user who claims a handle hides its results at once; showing them again, linked to the user's profile, needs a code the user places on the source's profile page, which the service reads once. Anyone else writes to the contact in the release, and staff hide the handle at once, in a step the service logs.
- **Relations between tables.** `players.source` points at the key of `player_sources`; `players.player_id` points at `lists.player_id` in the metagame release of the same build.

## Collection process

- **How was each row obtained?** From the handles in the metagame's lists, as each source published them. The build gives each handle its pseudonym: the HMAC-SHA-256 of the source and the handle, normalised as the core normalises it, under a key kept outside any repository. `show_handle`, `profile_url`, `title`, and `games` come from the source's definition, which refuses a `profile_url` that is not an https address with `{handle}` in it, or one given without a `title` and `games`. A source that names players and gives no `title` is titled by its id, and one that gives no `games` has none.
- **Under what terms?** Each source's, as recorded in the rights register.

## Distribution

- **Where is it released?** To the private channel alone, for the service, which loads it with a credential of its own. `riffle release stage players` stages it from the private build's `players` and `player_sources` tables (`PRIVATE_DATASETS` in `src/riffle/releases/staging.py`). It is the one dataset whose tables may name a person; staging and the release check refuse such a table in every other dataset. No public channel or deposit holds it.

## Preprocessing

- **What was done to the raw data?** None beyond the pseudonym: the handle is kept as the source wrote it, and is normalised only to make the pseudonym, so one player written two ways is one player.

## Uses

- **What should it not be used for?** Anything but showing a handle where its source allows it and checking a claim to it. It is not to be republished, or used to identify a player anywhere else.
- **What could go wrong?** A pseudonym is made from one source and one handle, so a person who plays under two handles, or on two sources, has two pseudonyms. Two people may use the same handle on different sources.

## Maintenance

- **How are errors reported and fixed?** Through the contact in the release, which is the legal address rather than a public tracker, since a request names the person who makes it.
