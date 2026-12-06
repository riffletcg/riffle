# Verify a release

A Riffle release is a folder of tables and the files that describe them, signed by Riffle's release workflow and listed in a signed index. Verifying one proves three things: that every file is the file Riffle published, that Riffle's release workflow signed it, and that the release is still current rather than withdrawn or replaced by an older copy. This page says where releases are, what one holds, and how to check it with Riffle or by hand.

## Where releases are

| Channel | Address | Kept |
|---|---|---|
| `latest` | `https://data.riffletcg.gg/latest/<dataset>/<version>/` | the newest seven versions of each dataset; each is locked for seven days |
| `deposit` | `https://data.riffletcg.gg/<dataset>/<version>/`, and the same files at Zenodo under the release's DOI | for good; each is locked for a year |

The bucket's index, `https://data.riffletcg.gg/index.json`, lists every release on it, which version of each dataset is current on each channel, and any release that was withdrawn, with the reason and the release that replaces it. The index is signed too, carries a serial number that only grows, and expires seven days after it was signed, so a reader can tell a current index from an old one served again.

A version reads `MAJOR.YYYYMMDD.N`: the major version of the dataset's schema, the UTC day the release was made, and a count of that dataset's releases that day, starting at 0. The major version stays 0 while the schema may still change; from 1 on, a change that breaks a reader raises it.

## What a release holds

| File | What it is |
|---|---|
| `manifest.json` | what the release is: its dataset, version, channel, the build and code it came from, its tables with their rows and digests, its sources and their attributions, and its coverage |
| `manifest.json.sigstore.json` | the manifest's signature, as a Sigstore bundle |
| `SHA256SUMS` | the SHA-256 digest of every other file, in the format `sha256sum -c` reads |
| `SHA256SUMS.sigstore.json` | the checksums' signature |
| `<table>.parquet`, `schema/<table>.json` | each table, and its Arrow schema |
| `<table>.csv` | each flat table under 100,000 rows, for tools that do not read Parquet |
| `items/<id>.json`, `sets/<id>.json` | every table's rows for one item or one set |
| `README.md`, `datasheet.md` | how to use the release, and how it was made, what it covers, and what it does not |
| `CITATION.cff`, `croissant.json`, `datapackage.json` | how to cite it, and its description for data catalogues |
| `provenance.intoto.json` | an in-toto statement of what was built, from what, and by what |
| `diff.json`, `CHANGELOG.md` | what changed since the version before on the same channel |

A deposit also holds `<table>.zip` for each table, an archive of the table's folders. Zenodo keeps files without folders, so the copy at Zenodo holds the top-level files and the archives only; the reader checks it from those.

## Check a release with Riffle

Riffle's reader needs Python, Riffle, and [cosign](https://docs.sigstore.dev/cosign/system_config/installation/), Sigstore's signing tool. It does not need pyarrow or any database: it reads JSON and checks digests.

```sh
riffle release read https://data.riffletcg.gg/latest/catalog/0.20261202.0/
```

It prints the release, how many files matched their digests, when each signature was recorded in Sigstore's transparency log, the DOI if there is one, and that the release is listed in the signed index. It checks, in order:

1. The index's signature, by Riffle's release workflow.
2. That the index meets its contract, that its serial is no lower than the highest this machine has seen for the bucket, and that it has not expired. The serials seen are kept in `$XDG_STATE_HOME/riffle/release-indexes.json`.
3. That the index lists this version, that the manifest's digest matches the index's entry, and that the release has not been withdrawn.
4. The manifest's and the checksums' signatures.
5. That the manifest meets its contract, and that every file in `SHA256SUMS` matches its digest.

Anything that does not hold exits 3 with the reason. `--json` prints the same as one JSON object, with `verified`, and, when it fails, `code` and `reason`.

A release of a newer contract than the reader knows fails with the code `update_required`. Install a newer Riffle and read it again: an older reader never guesses at a format it does not know.

A folder can be read too, such as a copy downloaded from Zenodo:

```sh
riffle release read ~/Downloads/riffle-catalog-0.20261202.0
```

A folder on its own has no index beside it, so steps 1 to 3 are skipped and the output says nothing about the index. Check the release's entry in the bucket's index by hand (below) to know whether it was withdrawn.

## Check a release from Python

```python
from riffle.releases import read, UpdateRequired

release = read("https://data.riffletcg.gg/latest/catalog/0.20261202.0/", pinned={"printings": 0})
release.manifest["version"]
release.files
```

`read` raises `riffle.releases.Failed` when anything does not verify, and `UpdateRequired` when the release is newer than the reader. `pinned` names, by table, the newest schema major your code reads; a release with a newer major of a pinned table raises `UpdateRequired` instead of handing your code a table it does not expect.

## Check a release by hand

Nothing Riffle-specific is needed: `curl`, `sha256sum` (`shasum -a 256` on macOS), and cosign.

1. Download the release's files into a folder, and `cd` into it.

2. Check that Riffle's release workflow signed the manifest and the checksums.

```sh
cosign verify-blob --bundle manifest.json.sigstore.json --certificate-identity https://github.com/riffletcg/riffle/.github/workflows/release.yml@refs/heads/main --certificate-oidc-issuer https://token.actions.githubusercontent.com manifest.json && cosign verify-blob --bundle SHA256SUMS.sigstore.json --certificate-identity https://github.com/riffletcg/riffle/.github/workflows/release.yml@refs/heads/main --certificate-oidc-issuer https://token.actions.githubusercontent.com SHA256SUMS
```

3. Check every file against the checksums. A copy from Zenodo lacks the files inside folders, so add `--ignore-missing` there and check the archives instead.

```sh
sha256sum -c SHA256SUMS
```

4. Check the index the same way, and find the release in it.

```sh
curl -sO https://data.riffletcg.gg/index.json && curl -sO https://data.riffletcg.gg/index.json.sigstore.json && cosign verify-blob --bundle index.json.sigstore.json --certificate-identity https://github.com/riffletcg/riffle/.github/workflows/release.yml@refs/heads/main --certificate-oidc-issuer https://token.actions.githubusercontent.com index.json
```

In `index.json`, the release's entry under `datasets.<dataset>` gives the SHA-256 of its `manifest.json` as `manifest_sha256`, and `withdrawn`, `reason`, and `successor` if it was withdrawn. Check that `expires` is still in the future.

## Cite a release

Cite a deposit by its DOI, which its `CITATION.cff` gives. A release on `latest` has no DOI and is removed after seven newer versions; cite it by its dataset, version, and address only where no deposit will do.
