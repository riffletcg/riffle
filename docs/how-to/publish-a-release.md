# Publish a release

A release is one dataset of one build, published as signed files on a bucket and, for a deposit, at Zenodo under a DOI. Publishing is two steps: `riffle release stage` makes the release in the data directory, and the release workflow runs `riffle release publish`, which signs it and puts it where readers find it. This page says what you set up once, how to rehearse the deposit sequence before it counts, and how to publish.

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

A table made only from Riffle's own curation needs no permission. A table with a column that names a person (`handle`, `user_id`, `email`) is refused. In a table built from data people chose to share, a cell is kept only when it is drawn from at least `min_contributors` people, none holding more than `max_share` of it, and its change since the version before comes from at least `min_contributors` people too; both limits are in `curation/quality.toml`.

Staging then compares the tables with the version before on the same channel, chooses the version, writes the descriptions, and writes `SHA256SUMS` last. It exits 3 when a table was refused, after staging the rest.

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

[datasets.metagame]
internal = true
```

`id` names this version of the row in every manifest that relied on it, so give a row a new `id` when its terms change. Keys under `[datasets.<name>]` override the row's for that dataset only. Each creator's keys in the description are written into the release's `CITATION.cff` as they are, so use its names (`family-names`, `given-names`, `orcid`).

### The build

A release names the container image and the tagged commit its build ran from, so a reader can run the same build again.

- Run the build inside Riffle's image, with `RIFFLE_IMAGE` set to the image's name by digest, such as `ghcr.io/riffletcg/riffle@sha256:…`. Staging refuses a build that ran outside an image.
- Tag the commit before the build runs. The build's manifest records the full commit, the tag at it, the platform, and the lockfile's digest, and staging takes them from there without asking git, so staging may run anywhere the build is kept. Staging refuses a build whose manifest names no tag.

### The buckets

Make three buckets: a public one, a private one, and a staging bucket that carries a staged release from the build machine to the release workflow. On Cloudflare R2:

1. Create the public bucket and connect it to the custom domain `data.riffletcg.gg`. Create the private bucket and the staging bucket, `riffle-staging`, with no public access.
2. Add bucket lock rules to the public bucket: seven days on the prefix `latest/`, and a year on each dataset's prefix, such as `catalog/`. Add a lock rule of at least seven days on each dataset's prefix in the private bucket. Leave the root of each bucket unlocked, so the index can be replaced.
3. Create an R2 API token with Object Read and Write on the three buckets only.
4. Give [rclone](https://rclone.org/) a remote for R2 with that token (`rclone config`, provider Cloudflare), named here `r2`.

Riffle never replaces an object: putting different bytes where one already is fails, and putting the same bytes again does nothing. The bucket's lock rules are what stop anything else from deleting a release early.

### The release workflow

A real publish runs in the repository's release workflow, `.github/workflows/release.yml`, for the reason under Signing. In the repository's settings:

1. Add the repository secrets the workflow reads: `RIFFLE_ZENODO_TOKEN` (below), and the R2 token's `R2_ACCESS_KEY_ID` and `R2_SECRET_ACCESS_KEY`, with the account's S3 address as `R2_ENDPOINT` (`https://<account id>.r2.cloudflarestorage.com`).
2. Make an environment named `release` and give it a required reviewer. The workflow's job runs in that environment, so every publish waits for the reviewer.

The workflow runs only when started by hand, and only from `main`. Readers accept a signature only from the workflow's identity on `main` (`TRUST` in `src/riffle/releases/signing.py`); a run from a tag would sign with the tag's identity, which matches nothing a reader trusts, so the workflow refuses to run anywhere else.

### Zenodo

1. On [Zenodo](https://zenodo.org), make a personal access token with the scopes `deposit:write` and `deposit:actions`.
2. Give it to the release workflow as the repository secret `RIFFLE_ZENODO_TOKEN`. For a deposit staged on the build machine, which reserves the DOI, give it to Riffle there too: as `RIFFLE_ZENODO_TOKEN`, or, under systemd, as a credential named `zenodo` (`LoadCredential=zenodo:/etc/riffle/credentials/zenodo`).

For the rehearsal, make a second account and token on [Zenodo's sandbox](https://sandbox.zenodo.org). A sandbox DOI begins `10.5072` and resolves nowhere.

### Signing

Releases are signed keylessly with [cosign](https://docs.sigstore.dev/cosign/system_config/installation/): the signature binds the file to the identity of whatever signed it, recorded in Sigstore's public transparency log. Readers accept only signatures by Riffle's release workflow, `https://github.com/riffletcg/riffle/.github/workflows/release.yml@refs/heads/main`. So a real publish has to run inside that workflow, where cosign takes the workflow's own identity; a signature made on another machine carries that machine's identity, and every reader refuses it.

### The settings

Name the buckets and Zenodo in the `[release]` table of the config file.

```toml
[release]
public = "r2:riffle-data"
private = "r2:riffle-private"
zenodo = "https://zenodo.org/api"
signer = "cosign"
url = "https://data.riffletcg.gg"

[release.rehearsal]
public = "r2:riffle-rehearsal"
private = "r2:riffle-rehearsal-private"
zenodo = "https://sandbox.zenodo.org/api"
signer = "stand-in"
url = "https://rehearsal.data.riffletcg.gg"
```

A value that starts with `/`, `~`, or `.` is a folder that stands in for a bucket; anything else is an rclone remote. `zenodo = "stand-in"` keeps deposits on this machine, and `signer = "stand-in"` signs with a key only this machine checks; both are for rehearsals. `url` is where the public bucket is read from, and a rehearsal reads every release back from it.

## Rehearse the deposit

A deposit cannot be undone: once Zenodo publishes a record, its files never change and its DOI resolves for good. So rehearse the whole sequence first.

```sh
riffle release rehearse catalog
```

This stages a deposit of the dataset's current build and publishes it, first straight through and then once with a failure after each step: stage, verify, sign, deposit, record, upload, and index. After each failure and after its recovery, it checks that nothing is listed without its DOI, that no draft is left at Zenodo, that every listed release verifies, and that the copy at Zenodo verifies from its own files. All of it runs against folders and a stand-in for Zenodo in a scratch folder under `releases/.rehearsal/`; nothing leaves the machine. It writes a run record, prints one line per run, and exits 3 when a check did not hold.

```sh
RIFFLE_ZENODO_TOKEN="$(cat ~/.config/riffle/zenodo-sandbox)" riffle release rehearse catalog --sandbox
```

`--sandbox` runs the same sequence against the `[release.rehearsal]` table: Zenodo's sandbox and a test bucket. The test bucket must be readable at its `url`. Keep `signer = "stand-in"` there unless the rehearsal runs inside the release workflow, for the reason under Signing. This command has not been run yet: run it once, and read its run record, before the first real deposit.

## Publish

Stage the dataset's current build on the build machine, copy what was staged to the staging bucket at the same path, and start the release workflow from `main` with the release's name.

```sh
riffle release stage catalog
rclone copy ~/.local/share/riffle/releases/catalog/0.20261202.0 r2:riffle-staging/releases/catalog/0.20261202.0
gh workflow run release.yml --ref main -f release=catalog/0.20261202.0
```

`stage` prints each table it refused or left out and each release it staged, with its channel and folder. The staged folder is `releases/<dataset>/<version>` in the data directory, and its copy goes to `r2:riffle-staging/releases/<dataset>/<version>`. `--build <id>` stages an older build than the current one.

The workflow waits for the `release` environment's reviewer, fetches the release from the staging bucket, and runs `riffle release publish` on it, which prints where it was published and the index's new serial. A release is named `<dataset>/<version>`, or `private/<dataset>/<version>` for the private channel, both in the bucket's path and in `release=`. Whatever the publish left in the staged folder is attached to the run as the artifact `published`, for the build machine to take back.

For a deposit, stage with `--deposit`. Staging reserves the draft and its DOI at Zenodo before writing the checksums, so the DOI is in every file that cites the release.

```sh
riffle release stage catalog --deposit
rclone copy ~/.local/share/riffle/releases/catalog/0.20261202.1 r2:riffle-staging/releases/catalog/0.20261202.1
gh workflow run release.yml --ref main -f release=catalog/0.20261202.1
```

`riffle release list` lists the staged releases with their channels and DOIs.

### The steps, and what to do when one fails

| Channel | Steps |
|---|---|
| `latest` | verify, sign, upload, index, prune |
| `deposit` | verify, sign, deposit, record, upload, index |
| `private` | verify, sign, upload, index |

Running the workflow again for the same release after a failure picks up where it stopped: a file already uploaded is skipped, and an index that already lists the release is left alone. For a deposit, `record` is the step where Zenodo publishes the record. A deposit that fails before it is abandoned: its draft is deleted at Zenodo, its staged folder is renamed `<version>.discarded`, and the publish says to stage a new version. Its version number is never used again. A deposit that fails after it is finished by running the workflow again.

`prune` removes the oldest releases on `latest` beyond the newest seven, once their lock has ended.

## Publish the engine's behaviours

The game engine makes its own release of each game's card behaviours, outside the build. It is published through the same steps once its folder's `manifest.json` names the catalog release it was built from, and that release is staged here with the same manifest digest.

```sh
riffle release external engine/behaviours/mtg
```

The folder's `manifest.json` gives `dataset`, `build_id`, `created`, `environment`, and `built_from` (the catalog release's `dataset` and `version`, and its `manifest_sha256`, which pins the exact release), and may give `game`. A folder that lacks any of the required ones, or names a release that is not here or not as named, is refused.

## Check what was published

```sh
riffle release read https://data.riffletcg.gg/latest/catalog/0.20261202.0/
```
