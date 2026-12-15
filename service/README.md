# Riffle's service

The service behind Riffle's apps and website: accounts, the current data release, notifications, moderation, search, the social parts, sync, lists, the collection, the market, and play. It is one program, `riffle-service`, written in Rust with axum and sqlx, over one Postgres.

## How it is laid out

The service is divided into areas. An area owns its tables, its migrations, its routes, and the interface the other areas call; it never reads another area's tables. Each area is a crate under `crates/areas/`:

| Area | What it holds |
|---|---|
| `accounts` | Sign-in by passkeys and by emailed links, sessions, tokens a user makes for their tools, consents, the wrapped keys of a user's private data, the security and access logs, the players of the private release, each handle shown only where its source lets it; handles a user claims in a source's public results (hidden at once, shown and linked to the claimant's profile once the service finds the claim's code on the handle's profile page, whose address the private release gives per source, and the sources that have one are a public list; a verified claim decides for its handle, and the latest verified takes it from any verified before, whose claimant is told), export, and erasure; an account staff close, hidden from everyone else at once, whose owner may read why and export their data for thirty days before it is erased; and the consent that lets a model read a person's lists, refused while no model provider is configured. |
| `catalog` | The current data release, read-only, loaded by partition and swapped in by moving one pointer. |
| `notifications` | What a user is told, and where: in the app, by email, by push, by webhook, and on a live stream. Every kind of notice and the sentence that tells it are written in one place (`kinds.rs`), and a sentence names only a notice's public fields, never anything from someone's encrypted data. The accounts area, which cannot call this one, says in its outbox when a verified claim of a handle is taken, and this area tells the user who held it. |
| `moderation` | Blocks, reports weighed by trust level, the review queue and how long its oldest text has waited, trust levels, and the handles staff hide for people who are not users; copyright notices and counter-notices that ask for what 17 U.S.C. 512(c)(3) and 512(g)(3) ask, a noticed text hidden at once and its author told, a counter-notice sent on to the claimant by mail or by staff, the text shown again twelve weekdays later unless staff mark that the claimant went to court, and an author's posting ended by three upheld notices. |
| `search` | Item search in the query language over the current release, and search over what people made public: profiles, and public lists by their names and the cards in them, each hit naming its owner's handle while their profile is public, and never the things of someone the reader blocked. |
| `social` | Profiles, and the names they give a reader for account ids, only from a profile that is public or the reader's own and never of someone the reader blocked; whether a person lets search engines index their profile and public lists (`search_indexing`), which the website turns into `noindex`; follows, likes, comments, playgroups, and their gauntlets. |
| `market` | Prices and their history from the current release, one product's or up to a hundred products' in one answer, each with its vendor's attribution and, for an affiliate, a disclosure; how many times a day each price link was followed, and nothing of who followed it; price alerts synced from devices and told through notifications when a release meets them. |
| `metagame` | Events and the lists placed in them, from the current release: a game's events, one event with its lists in the order they placed, each with its archetype where the release labels it, one list's lines, and one player's placings, each player named by their handle where the private release shows it and no claim or staff hides it, and linked to the public profile of the user whose verified claim decides for the handle, unless the reader, when signed in, blocked them. These answers are checked with the service each time a cache would use them, and a signed-in reader's are kept by no cache. |
| `lists` | Folders, lists, their versions, and custom items synced from devices; a readable version kept in the core's list text and read into its lines; a list or custom item shared by a secret link, with a group its owner is in, or with anyone, once moderation lets it be shown; people in a group with the owner who edit a list with them, each version saved into the owner's space; suggestions to a list's owner; and the `list` rows of the consented feed. Sharing beyond a link, and every read of a shared list, wait on the flag `lists.public_content`, as public profiles and the search of what people made public do too. |
| `collection` | Lots, locations, binders, the books that count their copies, and the collection files a person imported with each row's match, synced from devices; a readable transaction is kept with its money only when the core's ledger check passes (`riffle_core_math::ledger::check`), and is refused with the code of its first `ledger.*` problem otherwise; an imported file's rows matched against the release. |
| `store` | A store's page, shown once moderation passes it; its owner and staff, each member holding the store's keys sealed by the owner's device to their own key pair, and the key due to be replaced when a member leaves; the stock it publishes and the stores found to have a card; and its buylist priced from the market. |
| `trading` | Trades offered between people in a group: copies of a product or money from each side, a note that passes moderation, and one answer. The service holds the agreement only; each side's devices write it into their own books. |
| `play` | Tables, invitations, drafts dealt by the engine from a seed and the picks made, with bots in the empty seats and in the seat of anyone who keeps the draft waiting past its pick timer; each player's result; rank readings and game logs synced from devices; and the `match_result` rows of the consented feed. |
| `events` | Events a group's member holds for the group: registration, which each reader sees of their own; the list each player submits, either one the service can read or one version the player shares by its text, kept as it stood and locked when the event starts, which the organiser and the judges they appoint read, each judge's reading written in the player's access log; players with no account, whom the organiser enters with the list they handed in; the Swiss rounds and top cut the organiser plans, so a client can work out each player's chances of making the cut; the rounds and cut the game's tournament rules recommend; Swiss rounds paired up to the plan by the event's own game's rules, each table's result with its drawn games, and standings with each player's place and tiebreakers, which the judges read too, a player who erased their account after the event started staying in them as a deleted player; judge calls, which the organiser and the judges list and resolve; and a live stream of the event's changes, which a client that reconnects resumes from the last change it heard. |
| `overlays` | Pages a streamer adds to a broadcast: one of their lists or their own seat in a draft, off until turned on, read with a token of its own that is shown once. |
| `models` | A language model behind a seam, which turns words into a search expression the core's parser checks; it is told the game and, when asked, the asker's own lists, and each person's requests are limited. The provider is named at `/v1/models/provider`. No model is built; a copy without one refuses. |

Below the areas are the library crates they share:

| Crate | What it does |
|---|---|
| `kernel` | Ids, the acting user, the database as each role sees it, row-level security, the request checks, what every request and answer passes at the edge, problem documents and what the database's refusals mean, paging, the description's shared parts, the headers of a retirement and its refusal after the sunset, and the traits every area implements for export, erasure, moderation, and visibility. |
| `outbox` | An area's events, written in the transaction that makes the change and delivered by the relay. |
| `idempotency` | Stored replies to a request sent twice, kept in the transaction of the write. |
| `limits` | Rate limits per account, token, or address, advertised on every reply. |
| `flags` | Feature flags, the one more than one area asks (`lists.public_content`), and the age past which one fails the audit. |
| `channel` | Live updates between copies of the service, carried by Postgres, and the one way an area's live stream sends them: subscribed with `follow`, sent as server-sent events by `stream`, and resumed from `Last-Event-ID` with `last_heard`. |
| `mail` | The mail sender: any SMTP provider, or Amazon SES through its SMTP interface; one that sends nothing while no provider is configured; and a recorder for tests. |
| `egress` | The one way the service calls an address outside itself: HTTPS on the standard port to a public name only, checked again on every address the name resolves to, with a time limit and no redirects. Notifications send pushes and webhooks through it, and accounts read a handle's profile page. |
| `testing` | Scratch databases, the made-up data release, and the command that prepares every area's queries. |
| `releases` | Loading a dataset of a data release into an area's tables, and swapping it in, once the signed index, the manifest, and the checksums agree with the files and each signature is the release workflow's, and the index is no older than one a release was loaded from before; and the headers of an answer read from a release, which name it and let a cache keep the answer until the release changes. |
| `changes` | The server half of sync: each space's sequence, the version checks, the change log, tombstones, digests, and the routes under `/v1/sync`. The hourly sweep lets go of each deletion, and each change a later change to its row replaced, 90 days on, and a device behind either downloads its space again. An area whose rows sync implements `Synced`, and may add to the event of a readable row's change what another area needs of it, as lists adds the names of a list's cards and whether moderation lets it be shown, for search; a row is sealed unless its owner gave the consent `server_readable:<entity>`. A space is synced by its owner, and by the staff of the store it is when its owner made it a business space. |
| `consented` | The consented feed: each area's rows that a person chose to share with Riffle's database, one kind at a time under the consent `share_with_riffle:<kind>`, the kind being `lists`, `collection`, `match_results`, or `opened_packs`, written in the transaction that writes what they share, known by a keyed pseudonym, deleted when its contributor turns that kind off or erases their account, and served at `/v1/<area>/consented` to the platform's token alone, in the schemas in `contracts/consented/`. Also the minimum-count rule a cell of consented rows must meet, read from `curation/quality.toml` as the platform reads it. |
| `payments` | The seam money passes through, with a stand-in that takes no money. No real provider is built. The accounts area starts a supporter's checkout through it and marks the account a supporter when the provider reports the payment. |

`crates/app` is the one binary. It holds wiring and configuration and nothing else: it builds the areas in the order they depend on each other, hands each the others it may call, and puts every area's routes behind the same checks.

### How the areas are kept apart

Every area has a schema of its own name, a migration role that owns its tables, a runtime role that may use only that schema, and a definer role that cannot log in and owns the security-definer functions its policies ask, so that the migration role never acts while a request is served. A query on another area's table fails in the database, and fails at build time too, because each area's queries are prepared as its own runtime role. An area's crate may depend only on the crates of the areas it is allowed to call, which `kernel::areas::AREAS` lists. A few workers have roles of their own with policies as narrow as their job: the relay, the release load, erasure, and the staff screens.

Every table that holds a person's rows has row-level security that admits only the rows of the account or space the transaction acts for. The service sets who a transaction acts for at its start, for that transaction alone, so a pooled connection never carries one request's identity into the next.

Erasure is the one request that reaches every area in one transaction. It runs as the erasure role, area by area, and either all of it is committed or none of it is. What it leaves is the account's id with a date of deletion and no address, and one line in a log kept outside the database, so that a restore from a backup can erase the account again.

## Running it

```text
riffle-service bootstrap                 make the roles and schemas, as a superuser
riffle-service migrate                   run every area's migrations
riffle-service load-release [version]    load the catalog, search, and market datasets of a release, and the current players dataset of the private bucket when one is set
riffle-service serve                     serve requests, deliver events, and sweep
riffle-service openapi                   print the description of the routes
riffle-service health                    ask the copy on this machine whether it is up
```

`bootstrap` also makes the kernel functions the areas' migrations call, so a database bootstrapped before a migration that calls a new one, such as `kernel.compact_changes` or `kernel.withdrawable_consented`, needs `bootstrap` run again before `migrate`.

It is configured by environment variables that start with `RIFFLE_SERVICE_`. These are required:

- `ORIGIN`, the website's origin;
- `DATABASE_HOST`, `DATABASE_NAME`, and `DATABASE_CREDENTIALS` (a folder with one password file per role);
- `ERASURE_LOG`.

These are optional:

| Variable | What it sets | Default |
|---|---|---|
| `LISTEN` | The address the service listens on. | `0.0.0.0:8080` |
| `PUBLIC_URL` | Where clients reach the API, as its description names it. | `https://api.riffle.gg` |
| `TRUSTED_PROXIES` | The networks whose peers may name the visitor's address in `CF-Connecting-IP`, such as `127.0.0.1, ::1` or the container network cloudflared runs in. | none |
| `DATABASE_PORT`, `DATABASE_CONNECTIONS` | The database's port, and the most connections each role holds. | `5432`, `4` |
| `RELEASES` | Where public data releases are read from. | none |
| `PRIVATE_RELEASES` | Where the private bucket is read from, with the service's own read-only credential: the players dataset, which names players' handles and each source's profile page. Without it, no handle is shown and no claim can be verified. | none |
| `FLAGS` | The feature flags that are on, separated by commas. | none |
| `HELD_WORDS_FILE` | Words that hold a text for review, one to a line. | none |
| `READS_PER_MINUTE`, `WRITES_PER_MINUTE` | Requests one account or token may make of one area. | `600`, `120` |
| `ANONYMOUS_PER_MINUTE` | Requests one address may make of one area when nobody is signed in. | `1200` |
| `LISTINGS_PER_MINUTE` | Requests one caller may make of a route that lists other people's public content. | `60` |
| `MINIMUM_CLIENT` | The oldest app version whose changes sync accepts. | any |
| `SPACE_QUOTA_BYTES` | The most bytes one space may hold of synced data; the default is a guess. | 1073741824 (1 GiB) |
| `SMTP_URL`, `MAIL_FROM` | Mail through any SMTP provider at an address such as `smtps://user:password@host`, or `log` to write each message to the log, and the address it is sent from. Without a provider, Riffle sends no email: an emailed link is refused with `mail.off`, so sign-in is by passkey alone. | none |
| `SES_REGION`, `SES_USERNAME`, `SES_PASSWORD_FILE`, `MAIL_FROM` | Mail through Amazon SES's SMTP interface in a region, with the SMTP credentials SES issued; set instead of `SMTP_URL`, never with it. | none |
| `SUPPORT_EMAIL` | Where people who use Riffle write, which push services are given as the sender's contact. | `support@riffle.gg` |
| `LEGAL_EMAIL` | Where rights holders write, which a forwarded counter-notice tells a claimant to report a court action to. | `legal@riffle.gg` |
| `CONSENTED_SECRET_FILE`, `CONSENTED_READER_DIGEST` | The secret contributors' pseudonyms are made with, and the SHA-256 of the platform's feed token, so the service never holds the token. Set together or not at all; without them the feed answers that it is off. | none |

An object store's address takes `_ENDPOINT`, `_REGION`, `_ACCESS_KEY_ID`, and `_SECRET_ACCESS_KEY_FILE` after its own name.

Loading a release checks every signature with Sigstore's `cosign`, which must be on the path (the image carries it): each must be a bundle the release workflow of `riffletcg/riffle` made from `main`, the identity `SIGNER` in `crates/releases/src/signing.rs` names. The service keeps the serial of the newest index it loaded a release from, for each bucket by its address, in `kernel.release_indexes`, and refuses an index with a lower serial, which is older than what it has trusted and may have been replayed to serve a release since withdrawn (`releases.index_rolled_back`, logged with both serials), as TUF's rule against rollback prescribes. `bootstrap` makes that table, so a database bootstrapped before it existed needs `bootstrap` run again. A release that fails any check is not loaded, and the one served stays.

Without `TRUSTED_PROXIES`, every request's address is the peer that connected, which behind the tunnel is the tunnel itself: every visitor would then share one address's limit. Set it to where cloudflared connects from, and to nothing else, since anyone can send `CF-Connecting-IP`.

A database on another host is reached over TLS with its certificate and host name checked (`verify-full`), so a connection never falls back to plain text. The standard `PGSSLMODE` and `PGSSLROOTCERT` choose another mode (such as `disable` for a database on the same private network) and the authority that signed the database's certificate; without the second, the web's public authorities are trusted. A mode that is misspelt stops the start.

`GET /v1/health` answers without touching the database, and is what the outside prober and the image's health check ask. `GET /v1/ready` answers when the database answers and a release is loaded.

`Dockerfile` builds the image from the repository root; the file says how, and how to pin its two base images by digest, which needs a pull.

### Telemetry

The service writes its log as JSON lines to standard error. When `OTEL_EXPORTER_OTLP_ENDPOINT` names the collector on the service's host, such as `http://127.0.0.1:4318`, it also sends its traces, metrics, and logs there over OTLP (HTTP with protobuf), and the collector keeps them as files (ADR 0050); without it, the JSON log is all it writes. The other standard `OTEL_*` variables are honoured, such as `OTEL_METRIC_EXPORT_INTERVAL` (one minute unless it says otherwise). `health` and `openapi` never send anything. `RUST_LOG` chooses what is written and sent, `info` and above unless it says otherwise; `RUST_LOG=info,sqlx::query=debug` adds each statement to its request's span as an event, which carries the statement and never its values.

- **Traces.** One request is one trace, and the trace's id is the request's id, the one in `X-Request-Id`. Its span is named by its method and route, such as `POST /v1/social/comments`, and carries the route's area (`riffle.area`), the status, and every area whose database the request used (`riffle.areas`). A request whose `traceparent` gave it its id is a child of the caller's span. Each event the relay hands over, and each sweep, is a trace of its own. Only spans the service names under the `riffle::` target are sent, so a library's span never carries a value out.
- **Logs.** Every log line is sent too, with the trace and span it was written in.
- **Metrics:**

| Measure | What it counts | By |
|---|---|---|
| `http.server.request.duration` | The seconds each request took to answer. Its count is the number of requests, and its bucket at 0.2 s is the evidence for the 200 ms objective. | method, route, status, area |
| `riffle.rate_limit.refusals` | Requests refused for passing a rate limit. | area |
| `riffle.outbox.oldest_age` | The seconds the oldest undelivered event has waited, 0 when none waits, read every minute. | |
| `riffle.moderation.queue.oldest_age` | The seconds the oldest text waiting for review has waited, 0 when none waits, read every minute. Its objective is seven days, which `GET /v1/moderation/wait` gives anyone with the oldest wait: the log warns when a text passes it, and says when the queue is back within it. | |
| `riffle.database.pool.busy` | The share of a role's connections in use each time one more is asked for. A reading above 0.999 is a caller that waited for a full pool. | role |
| `riffle.sweeps` | Sweeps of what has expired. | outcome |

The privacy notice says the request log is kept 30 days, and the service cannot delete what it has handed on, so the host must keep the request log, and the JSON log that carries it, no longer than 30 days: the OpenTelemetry Collector's file exporter with `rotation` set to `max_days: 30`; the systemd journal, where standard error goes under systemd, with `MaxRetentionSec=30day` in `journald.conf`; and, if the service runs in a Docker container, the `journald` log driver, so that the journal's limit applies, because Docker's `json-file` and `local` drivers rotate by size alone and keep a line as long as it fits.

Telemetry carries ids, never what a person wrote, their name, or their address: routes are named by their template, users by their id, and addresses by their /24 or /48. A test sends requests full of a person's address, email, session, token, handle, name, and writing, and fails if any of them is in the spans, the log lines, the measures, or the JSON log.

### Stopping

On `SIGTERM` or Ctrl-C the service stops taking requests and finishes those under way; the relay, the sweep, and the readings finish the pass they are in, for at most 15 seconds; then the last telemetry is handed to the collector and the program exits. Docker's default of 10 seconds before it kills a container can cut that short, so stop it with `docker stop --time 30`, or set the same grace period wherever it runs.

## At the edge

Every request and answer passes the same checks before any area sees it, in this order:

1. **Its id.** A request takes the trace id of the W3C `traceparent` it carries, or a new random one in the same form. Every answer returns it in `X-Request-Id`, every problem document in `params.request_id`, and every log line written while it is served carries it, so a failure can be matched to its log lines.
2. **The request log**: one line per request with the method, the route, the status, the time, the request's id, the user's id, and the address cut to its /24 or /48. Never a body, a query, or a name.
3. **The headers that keep a browser safe**, on every answer: `X-Content-Type-Options: nosniff`, `Content-Security-Policy: default-src 'none'; frame-ancestors 'none'`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, and `Strict-Transport-Security: max-age=31536000; includeSubDomains`, without `preload` while the domain may still change, which the service sets itself so that it holds behind any proxy. An answer that may hold something private is `Cache-Control: no-store` unless its route says otherwise: one to a request with a cookie or a token, one that sets a cookie, and one to a change. A read sent with no credentials is public, and any site's page may read it (`Access-Control-Allow-Origin: *`, ADR 0037); a request with credentials never is. The exceptions are the paths an outside app's own page calls, which `CROSS_SITE` in `crates/app/src/lib.rs` names (OAuth's token, revocation, and client registration endpoints): a request to one with no cookie may come from any site, and its answer may be read there. A browser's preflight is answered here: for reads, and on those paths for a `POST` with `Authorization` and `Content-Type` as well.
4. **A panic** is answered as `request.failed`, with its message in the log and never in the answer.
5. **The time budget.** A request that has not started its answer in 10 seconds, twice the budget of one statement, is refused with `request.too_slow`, which may be retried; its transaction is rolled back.
6. **The client's headers**: `User-Agent` and `Accept`, or the request is refused with `request.headers_required`.
7. **Another site's page**: a change sent by one is refused with `request.cross_origin`, unless step 3 let it in.
8. **Who it acts for**: a session cookie, a device's access token, a personal token, or nobody.
9. **The body's budget**: at most 1 MiB, or 16 MiB for a push to sync, which carries many sealed rows; a larger body is refused with `request.body_too_large`. Each operation states its budget in the description, under `x-riffle-budget`.
10. **The area's rate limit.** A signed-in caller is counted per account or token, per area, separately for reads and changes. A request from nobody signed in is counted per address (an IPv4 address, or an IPv6 /64) against a generous limit; Cloudflare counts those first, and the service's own count holds a request that reaches it some other way. A route that lists other people's public content holds every caller to a lower limit as well, by layering `riffle_service_limits::listing` on itself. Each limit counts a sliding window: the current minute's requests, and the share of the minute before that the window still covers, so a caller cannot make twice the limit across the turn of a minute. Every answer advertises what is left in `RateLimit-Limit`, `RateLimit-Remaining`, and `RateLimit-Reset`, and a refusal says when to try again in `Retry-After`. Each count is one upsert in Postgres, behind the limiter's `Store`, so a key-value store can take the counters over when that cost shows.

Whatever an area refuses is a problem document with a stable code. The database's own refusals mean the same in every area: a broken uniqueness rule is `request.conflict` (409); a broken check, a text too long for its column, or a value of the wrong form is `request.value_invalid` (422); a reference to nothing is `request.reference_unknown` (422); a statement over its budget is `request.too_slow` (503); and a row written in someone else's name, which row-level security refuses, answers as if nothing were there (404).

A field a person wrote is checked with `kernel::request::bounded`, which trims it and refuses it, naming the field, when it is empty, too long, or holds a control character.

### Writes that are safe to send twice

A write that takes an `Idempotency-Key` stores its first result in the same transaction as the write itself, so the two commit or fail together. The same key with the same body gets the stored result again and changes nothing; the same key with another body is refused with `request.idempotency_key_reused`. Keys are kept for a day. An area adopts it in three steps: its migration calls `SELECT kernel.install_idempotency();`, its route takes `key: riffle_service_idempotency::Key` and names `params(riffle_service_idempotency::Key)` in its description, and its handler does its work inside `riffle_service_idempotency::once`, which hands the work the transaction and the request body. The work boxes its future (`move |tx, body| Box::pin(async move { ... })`) so the handler stays `Send`, and it takes anything else it uses by value, such as the user's id. The description then refers every such route to one shared `Idempotency-Key` parameter.

### Retiring part of the API

Within `/v1` only additive changes are made. Something announced as retiring is layered with `kernel::deprecation::announce`, which sends `Deprecation` (RFC 9745) and `Sunset` (RFC 8594) on every answer, the sunset no sooner than twelve months after the announcement (`NOTICE_MONTHS`, ADR 0037's proposal). Each retirement names where to go instead; from the sunset on, the route answers `410 Gone` with the problem `request.retired`, whose `params` give the sunset and that place. The retirement is announced in `CHANGELOG.md`, the API's changelog, under **Deprecated**.

### Feature flags

Unfinished work is merged behind a flag in `riffle_service::FLAGS` and switched on by `RIFFLE_SERVICE_FLAGS`. A test fails when a flag is older than 180 days (`riffle_service_flags::OLDEST`), so no flag becomes permanent.

## The description of the routes

`contracts/openapi.yaml` is generated from the code that serves the routes:

```text
cargo run -p riffle-service -- openapi > service/contracts/openapi.yaml
```

A test fails when the committed file differs from what the code generates. The areas' descriptions are merged into one, in which each schema name stands for one shape, so where two areas have types of the same name, each is given a name of its own with `#[schema(as = …)]`. A test fails when two areas give one schema name different shapes. The running service also serves it at `/v1/openapi.json`. Every refusal is a problem document (`application/problem+json`) with a stable `code`.

The merged description is completed in one place, `Service::describe`, with what every operation shares:

- each operation is named `<area>_<function>`, and a test fails when two share a name;
- each says who may call it: anyone, someone signed in (a session or a bearer token), or, for the consented feed, the platform's token. The operations open to anyone are listed in `OPEN` in `crates/app/src/lib.rs`, and a test sends every operation signed out and fails when the list and the routes disagree;
- the response headers are described once and referred to from each answer;
- every operation takes the reserved, optional `riffle-key` header, which no client needs today: a request with it is served exactly as one without (ADR 0037);
- each operation's budget is under `x-riffle-budget`;
- `info.version` is the API's own version, `riffle_service::API_VERSION`, and `servers` names `RIFFLE_SERVICE_PUBLIC_URL`.

## Tests

The tests run against a real Postgres, 17 or later. Each test binary makes its own databases, named `riffle_service_<name>_test`, with the service's roles, and drops only those. A test checks that every table of every area enables and forces row-level security, and that no role the service connects as is a superuser, passes row-level security, or owns a table. They use the local Postgres at `postgres://tcg@localhost:5432/postgres` unless `RIFFLE_SERVICE_TEST_POSTGRES` names another. When no Postgres answers, every test that needs one says so and passes without running.

```text
cargo test -p riffle-service --test service
```

Mail, push messages, webhooks, and the object stores are replaced by recorders, so nothing leaves the machine. No data release exists yet, so the catalog's tests load a made-up release from `riffle_service_testing::release`, written at test time in the published layout: `index.json`, a manifest per version with each file's size, digest, and row count, and one Parquet file per table, each signed index, manifest, and `SHA256SUMS` with a bundle beside it. The fixture signs with the stand-in signer of `riffle_service_releases::signing`, which the tests check against; a test also writes the private bucket's players dataset.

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

These numbers say only that this machine, with the made-up release of a dozen cards, meets the objective with room to spare. They are not a measurement of the host the service will run on, of a real release, or of a network between the client and the service. They were taken before requests from nobody signed in were counted by the service too, which adds one upsert to each of the four anonymous routes.

## The proof of the service's language

The service could have been written in Rust or in Django. The proof was to build the accounts area and the lists area twice, once in each, and judge the two on four things. Rust with axum and sqlx is the recommended arm, and it is the one built here. **The Django arm was not built, so the proof has not been run:** what follows measures the Rust arm alone, which says whether it passes each test and not whether it is the better of the two. The Rust arm was measured with accounts and the areas that existed then; the lists area has been built since.

1. **Sign-in with no protocol step written by Riffle.** Passed. Every step of the passkey ceremonies, registration and sign-in, is the `webauthn-rs` library's; `crates/areas/accounts/src/passkeys.rs` only stores what the library hands it between a ceremony's two requests. The tests run both ceremonies end to end against a software authenticator from the same project, and a tampered answer, a ceremony finished by someone who did not begin it, and a removed passkey are each refused. An emailed link is a random secret bound to the browser that asked for it, with no protocol of its own.
2. **The role rule.** Passed. Each area's runtime role may use only its own schema, which a test checks for every pair of areas, and a query on another area's table fails with "permission denied". Row-level security is tested on every table whose rows belong to one account, as each area's own role: acting for one account, a query that names another account's id reads nothing and changes nothing, and a row written in another account's name is refused. A test also holds each area's crate to the areas it may call.
3. **One transaction across two areas.** Passed. Erasure runs every area's part in one transaction as the erasure role. A test erases an account whose rows are in the accounts and social areas, with a third part that fails: afterwards the account still has its address and its session, its profile is still there, and nothing was written to the erasure log.
4. **The 200 ms objective.** Passed on a laptop, as the table above shows; the slowest route's 95th percentile was 22.7 ms in a debug build. It is still to be measured on the host.
