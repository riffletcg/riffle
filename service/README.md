# Riffle's service

The service behind Riffle's apps and website: accounts, the current data release, notifications, moderation, search, the social parts, sync, lists, the collection, the market, and play. It is one program, `riffle-service`, written in Rust with axum and sqlx, over one Postgres.

## How it is laid out

The service is divided into areas. An area owns its tables, its migrations, its routes, and the interface the other areas call; it never reads another area's tables. Each area is a crate under `crates/areas/`:

| Area | What it holds |
|---|---|
| `accounts` | Sign-in by passkeys and by emailed links, sessions, tokens a user makes for their tools, consents, the wrapped keys of a user's private data, the security and access logs, export, and erasure. |
| `catalog` | The current data release, read-only, loaded by partition and swapped in by moving one pointer. |
| `notifications` | What a user is told, and where: in the app, by email, by push, by webhook, and on a live stream. |
| `moderation` | Blocks, reports weighed by trust level, the review queue, copyright notices and counter-notices, and trust levels. |
| `search` | Item search in the query language over the current release, and search over what people made public. |
| `social` | Profiles, and the names they give a reader for account ids, only from a profile that is public or the reader's own and never of someone the reader blocked; follows, likes, comments, playgroups, and their gauntlets. |
| `market` | Prices and their history from the current release, each with its vendor's attribution and, for an affiliate, a disclosure; how many times a day each price link was followed, and nothing of who followed it; price alerts synced from devices and told through notifications when a release meets them. |
| `metagame` | Events and the lists placed in them, from the current release: a game's events, one event with its lists in the order they placed, one list's lines, and one player's placings. |
| `lists` | Folders, lists, their versions, and custom items synced from devices; a readable version kept in the core's list text and read into its lines; a list or custom item shared by a secret link, with a group its owner is in, or with anyone, once moderation lets it be shown; people in a group with the owner who edit a list with them, each version saved into the owner's space; suggestions to a list's owner; and the `list` rows of the consented feed. Sharing beyond a link waits on the flag `lists.public_content`. |
| `collection` | Lots, locations, binders, and the books that count their copies, synced from devices with the meaning of the platform's private dataset; a transaction whose lines all name an account must balance; an imported file's rows matched against the release. |
| `trading` | Trades offered between people in a group: copies of a product or money from each side, a note that passes moderation, and one answer. The service holds the agreement only; each side's devices write it into their own books. |
| `play` | Tables, invitations, drafts dealt by the engine from a seed and the picks made, with bots in the empty seats and in the seat of anyone who keeps the draft waiting past its pick timer; each player's result; rank readings and game logs synced from devices; and the `match_result` rows of the consented feed. |
| `events` | Events a group's member holds for the group: registration, which each reader sees of their own; the list each player submits, either one the service can read or one version the player shares by its text, kept as it stood and locked when the event starts; Swiss rounds, each table's result, standings, and judge calls, which the organiser lists and resolves. |
| `overlays` | Pages a streamer adds to a broadcast: one of their lists or their own seat in a draft, off until turned on, read with a token of its own that is shown once. |
| `models` | A language model behind a seam, which turns words into a search expression the core's parser checks; it is told the game and, when asked, the asker's own lists, and each person's requests are limited. No model is built; a copy without one refuses. |

Below the areas are the library crates they share:

| Crate | What it does |
|---|---|
| `kernel` | Ids, the acting user, the database as each role sees it, row-level security, the request checks, problem documents, paging, and the traits every area implements for export, erasure, moderation, and visibility. |
| `outbox` | An area's events, written in the transaction that makes the change and delivered by the relay. |
| `idempotency` | Stored replies to a request sent twice. |
| `limits` | Rate limits per account, token, or address, advertised on every reply. |
| `flags` | Feature flags. |
| `channel` | Live updates between copies of the service, carried by Postgres. |
| `mail` | The mail sender, with a recorder that sends nothing for tests. |
| `testing` | Scratch databases, the made-up data release, and the command that prepares every area's queries. |
| `releases` | Loading a dataset of a data release into an area's tables, checked against its manifest, and swapping it in. |
| `changes` | The server half of sync: each space's sequence, the version checks, the change log, tombstones, digests, and the routes under `/v1/sync`. An area whose rows sync implements `Synced`; a row is sealed unless its owner gave the consent `server_readable:<entity>`. |
| `consented` | The consented feed: each area's rows that a person chose to share with Riffle's database, one kind at a time under the consent `share_with_riffle:<kind>`, the kind being `lists`, `collection`, `match_results`, or `opened_packs`, written in the transaction that writes what they share, known by a keyed pseudonym, and served at `/v1/<area>/consented` to the platform's token alone, in the schemas in `contracts/consented/`. Also the minimum-count rule a cell of consented rows must meet, read from `curation/quality.toml` as the platform reads it. |
| `payments` | The seam money passes through, with a stand-in that takes no money. No real provider is built. The accounts area starts a supporter's checkout through it and marks the account a supporter when the provider reports the payment. |

`crates/app` is the one binary. It holds wiring and configuration and nothing else: it builds the areas in the order they depend on each other, hands each the others it may call, and puts every area's routes behind the same checks.

### How the areas are kept apart

Every area has a schema of its own name, a migration role that owns its tables, and a runtime role that may use only that schema. A query on another area's table fails in the database, and fails at build time too, because each area's queries are prepared as its own runtime role. An area's crate may depend only on the crates of the areas it is allowed to call, which `kernel::areas::AREAS` lists. A few workers have roles of their own with policies as narrow as their job: the relay, the release load, erasure, and the staff screens.

Every table that holds a person's rows has row-level security that admits only the rows of the account or space the transaction acts for. The service sets who a transaction acts for at its start, for that transaction alone, so a pooled connection never carries one request's identity into the next.

Erasure is the one request that reaches every area in one transaction. It runs as the erasure role, area by area, and either all of it is committed or none of it is. What it leaves is the account's id with a date of deletion and no address, and one line in a log kept outside the database, so that a restore from a backup can erase the account again.

## Running it

```text
riffle-service bootstrap                 make the roles and schemas, as a superuser
riffle-service migrate                   run every area's migrations
riffle-service load-release [version]    load the catalog, search, and market datasets of a release
riffle-service serve                     serve requests, deliver events, and sweep
riffle-service openapi                   print the description of the routes
riffle-service health                    ask the copy on this machine whether it is up
```

It is configured by environment variables that start with `RIFFLE_SERVICE_`: `ORIGIN`, `DATABASE_HOST`, `DATABASE_NAME`, `DATABASE_CREDENTIALS` (a folder with one password file per role), `SMTP_URL` (or `log`), `MAIL_FROM`, and `ERASURE_LOG` are required. `RELEASES`, `LISTEN`, `DATABASE_PORT`, `DATABASE_CONNECTIONS`, `FLAGS`, `HELD_WORDS_FILE`, `READS_PER_MINUTE`, `WRITES_PER_MINUTE`, `MINIMUM_CLIENT` (the oldest app version whose changes sync accepts), and the pair `CONSENTED_SECRET_FILE` (the secret contributors' pseudonyms are made with) and `CONSENTED_READER_DIGEST` (the SHA-256 of the platform's feed token, so the service never holds the token) are optional; without the pair the feed answers that it is off. An object store's address takes `_ENDPOINT`, `_REGION`, `_ACCESS_KEY_ID`, and `_SECRET_ACCESS_KEY_FILE` after its own name.

`GET /v1/health` answers without touching the database, and is what the outside prober asks. `GET /v1/ready` answers when the database answers and a release is loaded.

`Dockerfile` builds the image reproducibly from the repository root; the file says how, and which two base-image digests must be filled in before the first build.

## The description of the routes

`contracts/openapi.yaml` is generated from the code that serves the routes:

```text
cargo run -p riffle-service -- openapi > service/contracts/openapi.yaml
```

A test fails when the committed file differs from what the code generates. The areas' descriptions are merged into one, in which each schema name stands for one shape, so where two areas have types of the same name, each is given a name of its own with `#[schema(as = …)]`. A test fails when two areas give one schema name different shapes. The running service also serves it at `/v1/openapi.json`. Every refusal is a problem document (`application/problem+json`) with a stable `code`.

## Tests

The tests run against a real Postgres, 17 or later. Each test binary makes its own databases, named `riffle_service_<name>_test`, with the service's roles, and drops only those. They use the local Postgres at `postgres://tcg@localhost:5432/postgres` unless `RIFFLE_SERVICE_TEST_POSTGRES` names another. When no Postgres answers, every test that needs one says so and passes without running.

```text
cargo test -p riffle-service --test service
```

Mail, push messages, webhooks, and the object stores are replaced by recorders, so nothing leaves the machine. No data release exists yet, so the catalog's tests load a made-up release from `riffle_service_testing::release`, written at test time in the published layout: `index.json`, a manifest per version with each file's size, digest, and row count, and one Parquet file per table.

After changing a migration or a query, prepare the queries again so a build needs no database:

```text
cargo run -p riffle-service-testing --bin prepare-queries
```

### The 200 ms objective

An API read must answer in under 200 ms at the 95th percentile, at the service. A measurement of the reads a client makes most is a test of its own, left out of a plain run:

```text
cargo test -p riffle-service --test service load -- --ignored --nocapture
```

It sends 2,000 reads per route, 8 at a time, through the whole program and a real Postgres, with 4 connections per role, after a round to warm the pools and caches. On 2026-12-02, on a laptop (Apple silicon, Postgres 18 in Docker on the same machine), in a debug build:

| Route | p50 (ms) | p95 (ms) | p99 (ms) | Slowest (ms) |
|---|---:|---:|---:|---:|
| `GET /v1/catalog/games/mtg/items/{item_id}` | 5.6 | 6.4 | 6.8 | 8.4 |
| `GET /v1/catalog/games/mtg/sets/{set_id}/printings` | 2.8 | 3.3 | 3.6 | 4.1 |
| `GET /v1/search/mtg/items?q=…` | 1.4 | 1.7 | 1.8 | 2.1 |
| `GET /v1/social/profiles/{handle}` | 1.2 | 1.5 | 1.6 | 1.7 |
| `GET /v1/accounts/me` | 7.1 | 22.7 | 30.7 | 121.0 |
| `GET /v1/notifications` | 5.0 | 16.2 | 24.5 | 33.8 |
| `GET /v1/accounts/sessions` | 6.6 | 20.8 | 26.9 | 128.9 |

These numbers say only that this machine, with the made-up release of a dozen cards, meets the objective with room to spare. They are not a measurement of the host the service will run on, of a real release, or of a network between the client and the service.

## The proof of the service's language

The service could have been written in Rust or in Django. The proof was to build the accounts area and the lists area twice, once in each, and judge the two on four things. Rust with axum and sqlx is the recommended arm, and it is the one built here. **The Django arm was not built, so the proof has not been run:** what follows measures the Rust arm alone, which says whether it passes each test and not whether it is the better of the two. The lists area is not part of this service yet, so the Rust arm was measured with accounts and the areas that exist.

1. **Sign-in with no protocol step written by Riffle.** Passed. Every step of the passkey ceremonies, registration and sign-in, is the `webauthn-rs` library's; `crates/areas/accounts/src/passkeys.rs` only stores what the library hands it between a ceremony's two requests. The tests run both ceremonies end to end against a software authenticator from the same project, and a tampered answer, a ceremony finished by someone who did not begin it, and a removed passkey are each refused. An emailed link is a random secret bound to the browser that asked for it, with no protocol of its own.
2. **The role rule.** Passed. Each area's runtime role may use only its own schema, which a test checks for every pair of areas, and a query on another area's table fails with "permission denied". Row-level security is tested on every table whose rows belong to one account, as each area's own role: acting for one account, a query that names another account's id reads nothing and changes nothing, and a row written in another account's name is refused. A test also holds each area's crate to the areas it may call.
3. **One transaction across two areas.** Passed. Erasure runs every area's part in one transaction as the erasure role. A test erases an account whose rows are in the accounts and social areas, with a third part that fails: afterwards the account still has its address and its session, its profile is still there, and nothing was written to the erasure log.
4. **The 200 ms objective.** Passed on a laptop, as the table above shows; the slowest route's 95th percentile was 22.7 ms in a debug build. It is still to be measured on the host.
