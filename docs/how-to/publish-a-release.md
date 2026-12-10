# Publish a release

A release is one dataset of one build, published as signed files on a bucket and, for a deposit, at Zenodo under a DOI. Publishing is three steps: `riffle release stage` makes the release in the data directory of the build machine; the release workflow checks it and signs it; and `riffle release publish`, back on the build machine, puts it where readers find it. This page says what you set up once, how to rehearse the deposit sequence before it counts, and how to publish.

[Verify a release](verify-a-release.md) says what a release holds and how a reader checks it.

## The three channels

| Channel | Where | For | Kept |
|---|---|---|---|
| `latest` | the public bucket, under `latest/<dataset>/<version>/` | every release of a dataset its sources allow | the newest seven, each locked for seven days |
| `deposit` | the public bucket, under `<dataset>/<version>/`, and at Zenodo | a release that should be cited, with a DOI | for good, each locked for a year |
| `private` | the private bucket, under `<dataset>/<version>/` | tables whose sources let Riffle show their data but not redistribute it | as long as the bucket's rules keep them |

Each bucket has a signed `index.json` at its root. It is the only object ever replaced, and a release is listed in it last, once everything else is in place.

## What staging decides

`riffle release stage <dataset>` takes the dataset's tables from a build and decides each table by its sources' rows in the rights register:

- every source may be redistributed: the table is released;
- a source may only be shown: the table goes to the private channel;
- a source is kept internal: the table is left out, and the source is named nowhere in the release;
- a source allows neither, or has no row: the table is refused, naming the source.

A table made only from Riffle's own curation needs no permission. A publisher's rules text is released only where its source's row sets `text_released = true`; otherwise the release keeps each document's headings and the publisher's address ([Add a rules document](add-a-rules-document.md)). A table with a column that names a person (`handle`, `user_id`, `email`) is refused, except in the `players` dataset: it is released from the private build's `players` and `player_sources` tables to the private channel alone, for the service ([its datasheet](../reference/datasheets/players.md)), and `PRIVATE_DATASETS` in `src/riffle/releases/staging.py` names its tables. In a table built from data people chose to share, a cell is kept only when it is drawn from at least `min_contributors` people, none holding more than `max_share` of it, and its change since the version before comes from at least `min_contributors` people too; both limits are in `curation/quality.toml`.

Staging then compares the tables with the version before on the same channel, chooses the version, writes the descriptions, and writes `SHA256SUMS` last. A release that would hold a picture, or a link into the picture cache, is refused before the checksums are written, and nothing is staged. It exits 3 when a table was refused, after staging the rest.

Beside the tables, a release holds one JSON file for each item, set, list, and event, with that thing's rows from every table, for the edge and the website. In the market release, `items/<item_id>.json` holds the item's printings' prices from the newest day each printing has, under the table's name (`prices`, `graded_prices`); every day stays in `prices.parquet`. `NEWEST` in `src/riffle/releases/staging.py` names the tables cut to the newest day.

## Check a staged release

```sh
riffle release check catalog/0.20261202.0
```

The check reads the staged folder and names every problem, or says the release passes:

- the manifest meets its contract, which holds each source's permission to the channel, and every file `SHA256SUMS` lists matches its digest;
- every file in the folder is in `SHA256SUMS`, apart from the signatures the manifest names;
- every source the release attributes has a permission recorded, and no table names a person, unless the release is of the `players` dataset;
- the files the bucket will hold come to less than 1 GB, the budget of one release set;
- no file is a picture, or a link into the picture cache.

It exits 3 when anything does not hold. `--json` prints `passed` and the list of `problems`. `scripts/release-check.py` runs the same check on folders named by path. Publishing runs the check again as its first step, so nothing that fails it is ever signed.

## Once, before the first release

### The dataset's description

Write `curation/datasets/<dataset>.toml`. Every descriptive file of a release (README, datasheet, citation, Croissant, Data Package) is made from it.

```toml
version = 1
title = "Riffle catalog"
summary = "Every card, set, and printing of each game, with one permanent id per thing."
creators = [{ "family-names" = "Keltz", "given-names" = "Brandon M.", orcid = "https://orcid.org/0000-0000-0000-0000" }]
keywords = ["trading card games", "open data"]
licence = "CC-BY-4.0"
cadence = "every build, and quarterly as a deposit"
contact = "the issue tracker at https://github.com/riffletcg/riffle/issues"
caveats = ["Retired rows are kept, with the time they were retired."]
```

### The rights register

Each source the dataset is built from needs a row in the private curation folder, `register/<source>.toml` under the data directory's `private-curation`. Without a row, every table the source feeds is refused.

```toml
source = "scryfall"
id = "scryfall-2026-11-04"
redistribute = "yes"
show = "yes"
internal = false
attribution = "Card data from Scryfall"
attribution_url = "https://scryfall.com"
used_under = "Scryfall's API terms"
notices = ["A notice the publisher's own policy asks for"]
public = "yes"
text_released = false

[datasets.metagame]
internal = true
```

`id` names this version of the row in every manifest that relied on it, so give a row a new `id` when its terms change. `text_released` matters only for a publisher of rules documents, and is false when it is not there. Keys under `[datasets.<name>]` override the row's for that dataset only. Each creator's keys in the description are written into the release's `CITATION.cff` as they are, so use its names (`family-names`, `given-names`, `orcid`).

### The build

A release names the container image and the tagged commit its build ran from, so a reader can run the same build again.

- Tag the commit before the build runs, with a release tag of the platform such as `v0.4.0`. The build's manifest records the full commit, the tag at it, the platform, and the lockfile's digest, and staging takes them from there without asking git, so staging may run anywhere the build is kept. Staging refuses a build whose manifest names no tag.
- Run the build inside Riffle's image for that tag, `ghcr.io/riffletcg/riffle:<version>`, which the tag's release builds from `Containerfile` and attests ([Verify a release](verify-a-release.md) says how to check it). Name the image by its digest in `RIFFLE_IMAGE`; staging refuses a build that ran outside an image. Mount the tagged checkout at `/riffle`, so the build reads its commit and tag, and the data directory at `/data`:

```sh
podman run --rm -v "$PWD:/riffle:ro" -v "$RIFFLE_DATA:/data" -e RIFFLE_IMAGE=ghcr.io/riffletcg/riffle@sha256:… ghcr.io/riffletcg/riffle@sha256:… build run
```

### The settings

Name the buckets and Zenodo in the `[release]` table of the config file.

```toml
[release]
public = "r2:riffle-data"
private = "r2:riffle-private"
zenodo = "https://zenodo.org/api"
signer = "workflow"
staging = "r2:riffle-staging"
url = "https://data.riffle.gg"

[release.rehearsal]
public = "r2:riffle-rehearsal"
private = "r2:riffle-rehearsal-private"
zenodo = "https://sandbox.zenodo.org/api"
signer = "stand-in"
url = "https://rehearsal.data.riffle.gg"
```

A value that starts with `/`, `~`, or `.` is a folder that stands in for a bucket; anything else is an rclone remote. `signer = "workflow"` has the release workflow sign: the build machine signs nothing, checks every signature with cosign, and stages an index for signing in the bucket named by `staging`, which needs `gh` installed and signed in. `zenodo = "stand-in"` keeps deposits on this machine, and `signer = "stand-in"` signs with a key only this machine checks; both are for rehearsals. `url` is where the public bucket is read from, and a rehearsal reads every release back from it.

### What the private runbook holds

Making the buckets and their lock rules, the API tokens (the build machine's, which writes to the buckets, and the read-only one the release workflow reads the staging bucket with), the two release environments with their rules and secrets, and the Zenodo tokens for the real service and its sandbox are steps in the owner's private runbook, outside this repository (record 0016). This page assumes they are done: the build machine reaches the buckets through rclone, as the remote named `r2` here; it holds the Zenodo token as `RIFFLE_ZENODO_TOKEN` or, under systemd, as a credential named `zenodo`; and the release workflow can read the staging bucket.

Riffle never replaces an object: putting different bytes where one already is fails, and putting the same bytes again does nothing. The buckets' lock rules are what stop anything else from deleting a release early.

### Signing

No key signs a release (record 0020). The release workflow, `.github/workflows/release.yml`, reads what the build machine staged, recomputes every digest, and signs keylessly with [cosign](https://docs.sigstore.dev/cosign/system_config/installation/), as the workflow's own identity, which Sigstore's public transparency log records with the time it signed. The workflow returns the signatures and holds no token that could publish anything; the build machine publishes.

Readers accept a signature only from that workflow, run from the ref its channel's environment admits:

| Signed | Run from | Environment |
|---|---|---|
| a release on `latest` or `private`, and each bucket's index | `main` | `release-latest`, with no reviewer |
| a deposit | the release tag its build ran from | `release-deposit`, which waits for the owner's approval |

`TRUST` in `src/riffle/releases/signing.py` holds these identities, and [`contracts/keys/README.md`](../../contracts/keys/README.md) is the copy to trust. A signature made anywhere else carries another identity, and every reader refuses it.

## Rehearse the deposit

A deposit cannot be undone: once Zenodo publishes a record, its files never change and its DOI resolves for good. So rehearse the whole sequence first.

```sh
riffle release rehearse catalog
```

This stages a deposit of the dataset's current build and publishes it, first straight through and then once with a failure after each step: stage, verify, sign, deposit, record, upload, and index. After each failure and after its recovery, it checks that nothing is listed without its DOI, that no draft is left at Zenodo, that every listed release verifies, and that the copy at Zenodo verifies from its own files. All of it runs against folders and a stand-in for Zenodo in a scratch folder under `releases/.rehearsal/`; nothing leaves the machine. It writes a run record, prints one line per run, and exits 3 when a check did not hold.

```sh
RIFFLE_ZENODO_TOKEN="$(cat ~/.config/riffle/zenodo-sandbox)" riffle release rehearse catalog --sandbox
```

`--sandbox` runs the same sequence against the `[release.rehearsal]` table: Zenodo's sandbox and a test bucket. The test bucket must be readable at its `url`. Keep `signer = "stand-in"` there: only the release workflow signs for real, and only a release it has checked. A sandbox DOI begins `10.5072` and resolves nowhere. This command has not been run yet: run it once, and read its run record, before the first real deposit.

## Publish

On the build machine, stage the dataset's current build and copy what was staged to the staging bucket at the same path. Then start the release workflow with the release's name, from `main`:

```sh
riffle release stage catalog
rclone copy ~/.local/share/riffle/releases/catalog/0.20261202.0 r2:riffle-staging/releases/catalog/0.20261202.0
gh workflow run release.yml --ref main -f sign=release -f name=catalog/0.20261202.0
```

`stage` prints each table it refused or left out and each release it staged, with its channel and folder. The staged folder is `releases/<dataset>/<version>` in the data directory, and its copy goes to `r2:riffle-staging/releases/<dataset>/<version>`. `--build <id>` stages an older build than the current one. A release is named `<dataset>/<version>`, or `private/<dataset>/<version>` for the private channel, both in the bucket's path and in `name=`.

The workflow fetches the release with its read-only token and runs the release check above on it. It refuses a release whose channel does not match the ref, and a deposit run from any tag but the one its build ran from. It then signs `manifest.json` and `SHA256SUMS`, attests `provenance.intoto.json` as SLSA provenance, and reads the release back as a reader does, which checks each bundle against its channel's identity. The run returns the three bundles as the artifact `signed`. Take them back into the staged folder, and publish, with `run` set to the run's id, which `gh run list --workflow release.yml` shows under the title `release <name>`:

```sh
gh run download "$run" --name signed --dir ~/.local/share/riffle/releases/catalog/0.20261202.0
riffle release publish catalog/0.20261202.0
```

`publish` checks the release again and checks the bundles beside its files against the identity of its channel, so a release signed in the other environment is refused before anything is uploaded. A release whose bundles are not in its folder yet is refused, saying so, and nothing is uploaded; a deposit refused this way keeps its draft and its DOI. It then deposits, uploads, and lists the release in the bucket's index, and prints where it was published and the index's new serial.

`publish` has the index signed by a second, short run of the same workflow, from `main`, and waits for it. It puts the index it wrote in the staging bucket under its own SHA-256, as `r2:riffle-staging/indexes/<sha256>.json`, and starts the workflow through `gh` with `-f sign=index -f name=<sha256>`, which titles the run `index <sha256>`. The workflow checks the digest and the index's contract, signs it, and returns `index.json.sigstore.json` as `signed`; `publish` downloads it, checks it, and puts the signature and then the index. Until that run succeeds, the bucket keeps serving the index before it, and publishing again picks up from there. `withdraw` has its index signed the same way.

For a deposit, stage with `--deposit`, and start the workflow from the tag the build ran from, which the staged manifest names as `environment.code.tag`. Staging reserves the draft and its DOI at Zenodo before writing the checksums, so the DOI is in every file that cites the release. The run waits for the owner's approval in `release-deposit`.

```sh
riffle release stage catalog --deposit
rclone copy ~/.local/share/riffle/releases/catalog/0.20261202.1 r2:riffle-staging/releases/catalog/0.20261202.1
gh workflow run release.yml --ref v0.4.0 -f sign=release -f name=catalog/0.20261202.1
```

`riffle release list` lists the staged releases with their channels and DOIs.

### The steps, and what to do when one fails

| Channel | Steps |
|---|---|
| `latest` | verify, sign, upload, index, prune |
| `deposit` | verify, sign, deposit, record, upload, index |
| `private` | verify, sign, upload, index |

Publishing the same release again after a failure picks up where it stopped: signatures that still hold are kept, a file already uploaded is skipped, and an index that already lists the release is left alone. For a deposit, `record` is the step where Zenodo publishes the record. A deposit that fails before it is abandoned: its draft is deleted at Zenodo, its staged folder is renamed `<version>.discarded`, and the publish says to stage a new version. Its version number is never used again. A deposit that fails after it is finished by publishing it again.

`verify` is the release check above, run again; the release workflow ran it before it signed anything, so a release that holds a picture is never signed. `sign` keeps the workflow's bundles once each holds for the release's channel, and refuses when one is missing. `prune` removes the oldest releases on `latest` beyond the newest seven, once their lock has ended.

## Withdraw a release

A release that is wrong, or that a source, a publisher, or a person asks to take down, is withdrawn, never deleted: its entry in the bucket's signed index is marked with the time, the reason, and the version that replaces it, and stays marked for good. Every reader then refuses it, saying why and which version to read instead. The files stay where they are, under the bucket's lock.

```sh
riffle release withdraw catalog/0.20261201.0 --reason "a source asked for its data to be taken down" --successor 0.20261202.0
```

The name is the one the release was published under; `private/<dataset>/<version>` withdraws from the private bucket. `--successor` names a version the index lists and has not withdrawn; leave it out when nothing replaces the release yet. Withdrawing a version a second time keeps its first record. The index is signed again, by the release workflow's index run that `withdraw` starts and waits for, as under Publish. For a deposit, also ask Zenodo to withdraw the record, with the reason: Zenodo keeps the DOI and shows a tombstone page.

## Publish the engine's behaviours

The game engine makes its own release of each game's card behaviours, outside the build. It is published through the same steps once its folder's `manifest.json` names the catalog release it was built from, and that release is staged here with the same manifest digest.

```sh
riffle release external engine/behaviours/mtg
```

The folder's `manifest.json` gives `dataset`, `build_id`, `created`, `environment`, and `built_from` (the catalog release's `dataset` and `version`, and its `manifest_sha256`, which pins the exact release), and may give `games`, each game's item ids, and `parsed`, each parsed item's `parser_version` and the lines of its text left `unread`. The manifest's `coverage.behaviours` keeps, for each game, the share of its items at or above each status (`parsed`, `executes`, `tested`); an item the parser could not wholly read (source `needs_engine_change`) counts toward the whole but is on no rung. Each row of the table names its `face`, whether it was `carried` from the last release, its `parser_version`, and its `unread` lines. A folder that lacks any of the required ones, or names a release that is not here or not as named, is refused.

## Check what was published

```sh
riffle release read https://data.riffle.gg/latest/catalog/0.20261202.0/
```
