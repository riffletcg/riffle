# Riffle's website

The site at riffletcg.gg: a SvelteKit app in TypeScript that a Cloudflare Worker renders.
Every page is rendered on the server and works with JavaScript off.

## Run it

It needs Node 24 or later and pnpm. It needs no Cloudflare account: Wrangler runs the Worker on this computer.
It needs the shared core's WebAssembly package and the rules engine's, which are generated rather than kept in git: run `../core/bindings/generate wasm` and `../engine/bindings/generate` once, and again after the core or the engine changes.

```sh
pnpm install
pnpm dev
pnpm start
```

- `pnpm dev` is the development server, which reloads as files change.
- `pnpm start` builds the site and serves the built Worker in Wrangler's local runtime, at <http://localhost:8787>. This is what the browser tests run against.
- `pnpm start --var PSEUDO_LOCALES:1` also offers two made-up languages to a browser that asks for them: `en-XA`, which is long and accented, and `en-XB`, which runs right to left. They show text that would be clipped and layouts that would not mirror.

## Test it

```sh
pnpm lint
pnpm check
pnpm test:unit
pnpm test:e2e
```

- `pnpm lint` runs ESLint and Prettier in Google's TypeScript style; `pnpm format` fixes what it can.
- `pnpm check` type-checks the TypeScript and the components.
- `pnpm test:unit` runs the Vitest tests. One of them builds the site and fails if a built file names an address other than Riffle's own and the ones its pages link to.
- `pnpm test:e2e` builds the site, serves it with Wrangler, and drives Chromium with Playwright: every page loads, every response carries every header, no request leaves the site, and axe finds no accessibility violation. It prints each page's weight and each scan's result. Run `pnpm exec playwright install chromium` once before the first run.
- Before the browser tests, `tests/e2e/seed.ts` puts a made-up set of published datasets in each local Worker's bucket, built by `tests/fixtures/release.ts` from the core's own fixtures. Its recognition indexes are the core's fixture for Magic, made by a method the core cannot make fingerprints by, and one built for Flesh and Blood by the core's own method from made-up pictures, so the photo page is tested both ways. The bucket also holds a behaviours release built from its catalog release, as the release step publishes one: a manifest with its build's id whose `built_from` names the catalog release by version and by its manifest's SHA-256, and one document for each item, made from the engine's own behaviours by name. One card, Llanowar Elves, is marked as running but not tested, so the playtest page's refusal of an untested card is tested. The engine's own Flesh and Blood behaviours name none of the bucket's Flesh and Blood cards, so the release also holds a made-up behaviour for each of them, written from its type line and pitch, with numbers made up for its type. The tests that sign in, search with JavaScript off, sync, show a stream overlay, or use events and trades start a stand-in for the service (`tests/e2e/service.ts`) and run one file after another.
- The sync tests reload a page and check that a change waiting to be sent is still there. That is the browser's own storage at work: the site serves the tests from `localhost`, which the browser treats as a secure context, and Chromium lends the core's worker its storage there. One test takes the worker away to check the fallback, where the database stays in memory and leaving the page warns.
- The stand-in answers sync as the service does: another person's space is not found, a request out of the contract's form is refused whole with `sync.change_malformed` or `sync.entity_unknown`, a row sent in the clear is refused with `sync.not_readable`, an erased space answers `erased` to a push or a pull and `sync.erased` to digests, and `stream` sends the number the space reaches each time a change is accepted. A test erases an account with `service.erase(name)`. The stand-in keeps consents as the service does: only `share_with_riffle:` followed by `lists`, `collection`, `match_results`, or `opened_packs` may be agreed to, and agreeing again to the same words changes nothing. A test gives an account a stream overlay with `service.addOverlay(name, live)`, as the app a streamer makes one in would, and the overlay's page reads it with its token: an overlay that is off, deleted, or showing a list moderation holds is not found, and every read advertises the rate limit as the service does. It does not model tokens' scopes, since a browser's session holds every scope, nor the checks on rows the service may read, since the site sends none.
- The stand-in keeps groups, events, and trades as the service does (`tests/e2e/stand-in-groups.ts`): a group's events are its members' alone, registration is open until an event starts, a round is paired once the last has every result, and a trade is answered once, by the side whose turn it is. A test puts people in a group with `service.addGroup(name, people)`, writes a person's profile with `service.setProfile(name, profile)`, and has one person block another with `service.block(name, blocked)`; the stand-in names people as the service does. A list is submitted by sharing one version's text; the other form, naming a list the service can read, is refused, since the site makes no list readable.
- To repeat the sync tests, give them one worker, since the stand-in listens on one port: `pnpm exec playwright test collection.spec.ts --no-deps --repeat-each=10 --workers=1`.

An automated scan finds only some accessibility barriers. Before a launch, go through every page by hand with a keyboard and a screen reader.

## The shared core

The site keeps no copy of a rule the core holds. It calls the core for search and list text, for joining a release's three search tables into rows and naming the items a list can be built from (`search_dataset`; `searchData` in `src/lib/catalog.ts` gives the list matcher only those items' names and printings, so a token is found by search but no list line is matched to one), for a share's Wilson interval (`wilson`), for reading a photo and deciding which card it shows (`read_photo` and `recognize`), and for the keys, the local database, and sync.

- **In a page**, `loadCore()` in `src/lib/core.ts` fetches and compiles the WebAssembly once.
- **On the server**, `loadCore()` in `src/lib/server/core.ts` imports the module compiled (`.wasm?module`), because a Worker may not compile WebAssembly itself; the build hands the module to the Worker beside its code. It is imported when a page first needs it, since the build reads the server's code under Node. The development server renders under Node, so `vite.config.ts` compiles such an import there.
- **For the local database**, `src/lib/saved.ts` starts the core in a dedicated worker (`src/lib/core.worker.ts`) and asks it, before any sync call, to keep its databases in the browser's own storage (`sync_keep_in_browser`). The browser lends that storage only to a dedicated worker in a secure context, so there the collection and lists outlast a reload, and a change waiting to be sent is kept. Where the answer is `store.unavailable`, or the browser has no workers and the core runs on the page, the database stays in memory: the page says a waiting change is saved in this tab, and warns before the tab is left. The keys stay in the tab's memory either way, so after a reload the person unlocks again. While a page is unlocked it listens to the space's `stream` and syncs each time the service accepts a change from any device. A sync the service refuses keeps the queue and shows the refusal's words; a refused change is undone by the core and shown as a note; an erased account empties the browser and says so. Every code the page can show has its words under `problem.` in `messages/en.json`. Signing out, a sync answered with `request.sign_in_required`, and an erased account all call `forgetDevice()`: the tab forgets the keys, and the core removes the database from the browser's storage itself and it overwrites a row's bytes when the row is deleted, so no copy of the person's rows outlives the session. A sign-out made with JavaScript off cannot reach that storage, but nothing is put there without JavaScript.
- The browser lets one worker at a time open the database, so a tab holds the lock `riffle-db` (the Web Locks API) from before its worker starts until the page closes. A second tab waits for it and says so while it waits. A tab that signs out while another holds the database leaves the database to that tab, which finds the session ended the next time it syncs.
- The collection and lists pages also load the core on the page for what they work out as the person types. The worker loads its own copy of the module, at an address of its own, so on those two pages the browser downloads it twice.

## Sharing and stream overlays

- **Sharing with Riffle's statistics** is offered on the account page one kind at a time, `lists`, `collection`, `match_results`, and `opened_packs`, each its own consent `share_with_riffle:<kind>` and its own form, which works with JavaScript off. The version of the words a person agrees to is the start of the SHA-256 of that kind's English words, so changed words are a new version without anyone numbering them.
- **A stream overlay** is made in the app a streamer uses. Its page, `/overlays/live/<token>`, is what a broadcast tool shows: the site's server reads it from the service with the token and no session, shows it without the site's header and navigation, and lets no cache keep it. It reads the overlay again when the service's advertised rate limit allows, the rest of the window shared among the reads left in it, or each minute when the service advertises none: with a timer where scripts run, and a refresh in the page's head where they do not. A draft seat's cards are named from the catalog release's file for each item. The account page lists the account's overlays and turns each on or off, or deletes it.

## Events and trades

- **Events**, at `/events`, are held by a member of a group for the group. The pages are rendered on the server and work with JavaScript off: holding an event, registering and withdrawing, starting it, pairing each round, recording each table's result, calling a judge to one's table, standings, and finishing. The organiser sees who registered and the list each submitted, locked when the event starts. Each reader sees whether they registered and what they submitted, so the page offers Register or Withdraw, never both. A list is submitted from the list editor, which offers the account's open events once a version is saved. Submitting shares that one version's text with the event, and only once the person ticks the box that names the version; the editor says beside it that the text reaches Riffle readable, that only the organiser and the person read it, and how long it is kept. The list and its other versions stay encrypted. The organiser sees the judge calls once the event starts and resolves each with a few words.
- **Trades**, at `/trades`, are offered to someone who shares a group with the reader: cards and money from each side, and a note. Reading, answering, and withdrawing trades, and offering money alone, work with JavaScript off. Cards are matched to their printings in the browser through the core, as the collection matches them, so offering cards needs JavaScript, and a printing is named by its card, set, and number once the page has read the search tables.
- A page names people by the profile the service lets the reader see: one that is public and shown, or the reader's own, and never one of someone the reader blocked. Anyone else is named by the start of their account's id (`src/lib/people.ts`; the names are read by `src/lib/server/people.ts`).

## The rules engine

The playtest page, `/lists/playtest`, runs Riffle's rules engine (the npm package `riffle-engine`, from `../engine/bindings`). The list editor hands its list there with "Playtest this list".

- **Only this page loads the engine.** `src/lib/engine.ts` loads its WebAssembly, and only `src/lib/engine.worker.ts` imports it, so the build puts the 2 MB module beside that worker alone. The page starts the worker once a list is written or a game is replayed, so opening the page to read it costs nothing more. A browser with no workers is told the page cannot playtest there.
- **Coverage comes first.** As a list is written, the page asks the engine what it can play: each card's behaviour status, `tested`, `executes` (shown as "runs, not tested"), or `written`, or why there is none. Nothing can be run or played until the engine can play every card, and an experiment with a card below `tested` waits for the person to tick the box that asks for partial coverage.
- **Both games.** The page plays Magic: The Gathering and Flesh and Blood, chosen above the lists, and the list editor hands over a list's game with its text. Flesh and Blood's hero, weapons, and equipment are dealt with the deck. Its goldfish is played by the engine's `strike` pilot and asks nothing about lands. A game shows each seat's pitched cards, the size of each arsenal, the person's own arsenal, and their action points, and asks which card to pitch, which to defend with, and which to put into the arsenal, each as a question with a button for every option.
- **What the engine is given.** `src/lib/playtest.ts` hands the engine the search dataset's names and products of the items a list can be built from as the catalog, named by the catalog release's own identity (its dataset, its version, and its manifest's SHA-256), and the behaviours release as the release step publishes it: the game whose behaviours to read, its manifest's text, and the documents the lists need, fetched one item at a time from `/data/behaviours/<version>/behaviours/<item>.json` and handed over by their paths in the release. An item with no document has no behaviour. Coverage and a run take the same two, so a behaviours release built from another catalog release is refused in both, and a run names the real catalog release it used. A run's record downloads as `experiment.json`.
- **Refusals are worded by their reason.** A run or a definition the engine refuses (`engine.run_refused`, `engine.definition_invalid`) carries the problem that refused it as `reason`, a code and its values; the page shows that problem's words, with each item named as its card. Every such code has its words under `problem.run.` or `problem.definition.` in `messages/en.json`.
- **Experiments run in a worker of their own**, separate from the one coverage and games use, so stopping an experiment is stopping its worker. Each estimate is shown as a chart (`src/lib/components/EstimateChart.svelte`, one colour, the brand's purple, with a caption, a description, and the interval drawn across each bar) and as a table of the same numbers, with the exact value where the engine checks one.
- **A game is played one decision at a time** through the engine's `reset` and `step`. The page shows only the view the engine gives the person's seat: their own hand, what is in play, the graveyards, and counts of every hidden place. Each option is a button named by what it does; options that read alike are numbered. Once the engine answers, focus moves to the new decision, and a polite live region says the turn and step. The game downloads as the engine's state (its seed, its table, and the place of every choice); the page replays such a file by giving the engine the person's choices again from the seed, and refuses one that does not replay to the same log.

## Deploy it by hand

1. Set the new version in `package.json`, move the changelog's unreleased notes under it, and commit.
2. Tag that commit `web/v<version>` and push the tag. The licence page tells readers that the running site's source is under that tag, so the tag must exist before the site is live.
3. Run `pnpm install --frozen-lockfile`, then `pnpm lint`, `pnpm check`, and `pnpm test`.
4. Run `pnpm build`.
5. Run `pnpm exec wrangler login` once on the computer, then `pnpm exec wrangler deploy`.

Before the first deploy, give the Worker the site's address in `wrangler.jsonc`:

```jsonc
"routes": [{"pattern": "riffletcg.gg", "custom_domain": true}]
```

`static/.well-known/security.txt` expires on the date it names. Renew it before then; a unit test fails once the date has passed or is more than a year away.

## Where things are

| What                                                          | Where                                           |
| ------------------------------------------------------------- | ----------------------------------------------- |
| Every word a reader sees                                      | `messages/en.json`                              |
| Every response header                                         | `src/lib/headers.ts`                            |
| The site's address, and every outside address a page links to | `src/lib/site.ts`                               |
| The navigation                                                | `src/lib/navigation.ts`                         |
| Colours, type, and spacing                                    | `src/lib/styles/tokens.css`                     |
| The layout around every page                                  | `src/routes/+layout.svelte`                     |
| The games the site covers, and what each card page shows      | `src/lib/games.ts`                              |
| Reading published datasets from the bucket                    | `src/lib/server/release.ts`                     |
| Loading the shared core's WebAssembly in a page               | `src/lib/core.ts`                               |
| Loading it on the server                                      | `src/lib/server/core.ts`                        |
| The core in a dedicated worker, for the local database        | `src/lib/core.worker.ts`                        |
| Search on the device, over a release's search tables          | `src/lib/catalog.ts`                            |
| Shares and their intervals                                    | `src/lib/statistics.ts`                         |
| Photo import: reading a photo and the core's decision         | `src/lib/photos.ts`                             |
| Keys, the local database, and sync for a signed-in browser    | `src/lib/saved.ts`                              |
| Calls by name to a dedicated worker                           | `src/lib/worker.ts`                             |
| The playtest: what the engine is given and what it gives back | `src/lib/playtest.ts`                           |
| Events a group holds, and trades between its members          | `src/lib/events.ts`, `src/lib/trades.ts`        |
| How a page names a person, and where it reads the names       | `src/lib/people.ts`, `src/lib/server/people.ts` |
| Loading the rules engine, in its worker                       | `src/lib/engine.ts`                             |
| A chart of estimates with their intervals, and its table      | `src/lib/components/EstimateChart.svelte`       |
| The kinds of data an account may share, each its own consent  | `src/lib/sharing.ts`                            |
| A stream overlay's page, for a broadcast tool                 | `src/routes/overlays/live/[token]/`             |

A page that is a document, such as the privacy notice, is a list of message names handed to `src/lib/components/Document.svelte`.

## Where later work goes

- **A new area of the site** is a folder under `src/routes/` and one line in `src/lib/navigation.ts`.
- **A new language** is a file `messages/<language>.json` with the same names as `en.json`. Nothing else changes: the site answers in it for a browser that asks.
- **A new game** is an entry in `src/lib/games.ts`, its publisher's notice in `messages/en.json`, and its cards in the made-up bucket. Its pages, search, and lists follow from the release.
- **Reading cards from photos** goes through the core: `read_photo` makes a photo's fingerprint by the method its game's index names and reads the printed code, number, and language from the lines of text the browser found, and `recognize` decides. The page asks the core whether it can make fingerprints by the index's method, and says it cannot read photos where it cannot. The core's one method today, `exact-bytes-1`, recognises only the exact picture files an index was made from, and the page says so; `methodLimits` in `src/lib/photos.ts` holds what the page says about a method. The printed text comes from the browser's `TextDetector`, where it has one; few browsers do, and where it has none the page passes no lines and says the card is named from its picture alone. A better method needs no change here beyond the words, if any, about its limits.
- **The API client** is one module under `src/lib/`. If the API is served from another address, that address goes in `src/lib/site.ts` and under `connect-src` in `src/lib/headers.ts`, and the tests' lists of Riffle's own addresses grow by one.
- **A Worker variable** is declared in `src/env.ts`.
