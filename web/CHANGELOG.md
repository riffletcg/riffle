# Changelog

All notable changes to Riffle's website, newest first. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
versions follow [Semantic Versioning](https://semver.org/) (0.x: anything may change at a minor bump).
A release is tagged `web/v<version>`. Work in progress goes under **Unreleased**.

## [Unreleased]

### Added

- The website's shell, as a SvelteKit app that a Cloudflare Worker renders: the layout with a skip link, the navigation, the home page, a page for an address that has none, and an error page. Every page is rendered on the server and works with JavaScript off, in one light theme.
- The pages about the site: Data, Promises, Privacy, Terms, Publishers' notices, Licence and source, and Accessibility. The footer of every page carries Wizards of the Coast's fan content notice.
- Every response carries a content security policy that allows nothing from another site, and the `Strict-Transport-Security`, `X-Content-Type-Options`, `Referrer-Policy`, and `Permissions-Policy` headers. They are written once, in `src/lib/headers.ts`, for pages and static files alike.
- `/.well-known/security.txt` says where to report a vulnerability, and `/licences.txt` carries the licences of the packages built into the site.
- Every word is in `messages/en.json`, in ICU MessageFormat. The site answers in the language a browser asks for when it has that language's file, and sets the page's direction to match.
- Tests: a build that fails when a built file names another site, and browser tests that load every page, check every header, refuse any request to another site, and scan every page with axe.
- Card, set, search, metagame, event, and deck pages for Magic and Flesh and Blood, rendered on the server from the published release and readable with JavaScript off; each answer names its release, a withdrawn release is never served, and `/data/<dataset>/<version>/…` serves a release's files.
- Search on the device through the shared core over the search dataset, with the same results as the server.
- A collection for signed-in readers: cards added from list text or `collection.csv`, kept in step through sync, encrypted in the browser, and downloadable as `collection.csv`.
- A list editor for decks, armies, and cubes: format checks, problems by line, a curve, exact draw odds, downloads, and saved versions that can be compared.
- Photo import that decides each card through the core's recognition and asks when unsure; it reads photos once the core can.
- Each event's archetype shares as a chart with 95 percent intervals, a description, and a table of the same numbers.
- A playtest page for a list, at `/lists/playtest`, run by Riffle's rules engine in the browser. Before anything runs it shows which cards the engine can play, how far each is trusted, and why it cannot play the rest. It runs experiments, alone or against another list, in a background worker that can be stopped, and shows each estimate with its 95 percent interval as a chart and as a table. A person can play a game against the engine one decision at a time, by keyboard and with a screen reader, seeing only what their seat may see, and can download the game and replay it. The engine's WebAssembly loads only on this page, once a list is written. The list editor hands its list to the page.
- The made-up test bucket holds a behaviours release built from its catalog release.
- The account page offers each kind of sharing with Riffle's statistics, lists, collection, match results, and opened packs, on its own, as the service's consents `share_with_riffle:<kind>`, recording the version of the words agreed to.
- A stream overlay's page, `/overlays/live/<token>`, for a broadcast tool: a list's lines by section, or a draft seat's pack and pool by the cards' names, shown without the site's header, kept by no cache, and read again as often as the service's advertised rate limit allows. The account page turns each overlay on or off and deletes it.
- The playtest page downloads a run's record as `experiment.json`, which names the catalog release the run used.
- Words for the engine's run and definition refusals, `run.*` and `definition.*`, and for the service's `lists.group_unknown`, `lists.text_refused`, and `accounts.purpose_unknown`.
- Events at `/events`, for a group's members, working with JavaScript off: holding one, registering and withdrawing, starting it, pairing each round, recording results, calling a judge, standings, and finishing; the organiser sees each registration and its submitted list. The list editor submits a saved list to an open event.
- Trades at `/trades`, offered to someone who shares a group with the reader: cards matched to their printings in the browser, money from either side, and a note; answering, withdrawing, and offering money alone work with JavaScript off.
- The playtest page plays Flesh and Blood: a game is chosen above the lists, the hero, weapons, and equipment are dealt with the deck, a goldfish is played by the engine's own pilot for the game and asks nothing about lands, and a game shows pitched cards, arsenals, and action points and asks which card to pitch, to defend with, and to put into the arsenal, by keyboard and with a screen reader.
- The made-up test bucket's behaviours release holds a made-up behaviour for each of its Flesh and Blood cards, and the browser tests' stand-in for the service keeps groups, events, and trades as the service does.
- The event page lists the judge calls for the organiser once the event starts, and the organiser resolves each with a few words, with JavaScript off too.
- The list editor shares one saved version of a list with an event, by its text, once the person ticks the box that names the version; the words beside it say that the text reaches Riffle readable, that only the organiser and the person read it, and how long it is kept.

### Changed

- A list line is matched only to the items a list can be built from, as the core now names them, so a token is still found by search but no list line resolves to one; the list editor, the collection, and the playtest page all match this way.
- The list editor hands a list's game to the playtest page with its text, and offers the playtest for every game the engine plays.
- A second tab waits for the first to let go of the browser's database, and says so, instead of keeping its changes in memory. The core now removes the database itself when a person signs out, overwriting deleted rows, so the site no longer stops the worker and empties the browser's storage itself.
- The core reads true and false values in the search tables, so the site no longer leaves them out.
- The event page's chart is the estimate chart, which also draws means and exact values.
- The playtest page hands the engine the catalog with its release's dataset, version, and manifest's SHA-256, and the behaviours release as the release step publishes it, its manifest and its documents by path, for coverage and runs alike; it no longer makes an engine manifest of its own or names a catalog by a digest of the text it handed over. A refused run or definition is worded by the problem that refused it, with the cards it names.
- The browser tests' stand-in for the service keeps consents and stream overlays as the service does, and the made-up behaviours release's manifest carries a build id.
- The events and trades pages name people by the profile the service lets the reader see, and by the start of their account's id only when there is none. The event page offers Register or Withdraw by whether the reader registered, and says what they submitted. A list is no longer submitted by naming a list the service can read, which the site never makes.
- The sign-in browser tests find their own requests to the stand-in by what only they carry (a session, a token, an address, or a marking cookie) rather than by taking the last one, since other tests' pages reach the stand-in at the same time. The stand-in records each request's body for this.

- A signed-in browser's collection and lists outlast a reload: the core runs in a dedicated worker and keeps the local database in the browser's own storage, so a change made while Riffle cannot be reached is still there to send. Where the browser lends no such storage, the database stays in memory and the page warns before a waiting change is lost, as before.
- Photo import reads photos through the core: the core makes a photo's fingerprint by its index's method and reads the printed text the browser found, where the browser has a text reader. The page says when it cannot read photos for a game's index, that today's indexes recognise only the picture files they were made from, and when the browser cannot read a card's text.
- Sync follows the service's routes: an unlocked collection or lists page takes another device's change as soon as the service accepts it, through the space's event stream; a sync the service refuses says why and keeps what waits; a change the service refuses is undone and explained; and an erased account empties the browser. The browser tests' stand-in for the service answers as the service does.
- Signing out, a session the service says has ended, and an erased account remove this browser's stored copy of the collection and lists.
- The search dataset's three tables are joined by the core, and a share's 95 percent interval is worked out by the core, on the server as on the device. An interval's last digit may differ from before.
