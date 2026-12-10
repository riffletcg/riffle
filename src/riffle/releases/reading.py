"""Reading a release from a folder or address, and verifying all of it, without pyarrow.

``read`` takes a release's folder or its address on a bucket and checks, in order:

- the bucket's index, when the release sits in one: its signature, its contract, that it
  is no older than the newest index this machine has seen and not past its expiry, and
  that it lists this version, unwithdrawn, with this manifest's digest;
- the manifest: its signature by the identity its channel is signed by, that this reader
  knows its contract's major version, and that it meets the contract;
- ``SHA256SUMS``: its signature, and that the manifest's own digests agree with it;
- the provenance statement: its attestation by the same identity, holding this
  statement;
- every file it lists, against its digest.

It reports when each was signed, and the git ref the release workflow ran from when it
signed the manifest, as its certificate names it: for a deposit, the release tag.

A release is whole in either of its two layouts: the tree, as a bucket holds it, or a
deposit's, which keeps no folders and holds each table in an archive. In the tree an
archive may be absent when every file in it is present; in a deposit's layout a file in
an archive, or one in a folder, may be absent when its archive is present and verifies.

A contract whose major version is newer than this reader's, or a table whose schema
major is newer than the one a caller pins, is refused with the code ``update_required``,
never read as if it were the old one. This module needs only the standard library, and
httpx to read an address.
"""

import io
import json
import os
import zipfile
from collections.abc import Callable, Mapping
from dataclasses import dataclass, field
from datetime import datetime
from pathlib import Path
from typing import Any

from riffle.common import files, hashing, times
from riffle.common.errors import RiffleError
from riffle.releases import signing, validation
from riffle.releases.descriptors import where as release_path
from riffle.releases.signing import BUNDLE, TRUST, Cosign, Identity, Unsigned, Verifier

MANIFEST = "manifest.json"
SUMS = "SHA256SUMS"
INDEX = "index.json"
MANIFEST_MAJOR = 2
INDEX_MAJOR = 1


class Failed(RiffleError):
    """A release did not verify."""

    code = "failed"


class UpdateRequired(Failed):
    """A release is of a newer contract than this reader knows."""

    code = "update_required"


@dataclass(frozen=True)
class Release:
    """A release that verified, and what was checked."""

    manifest: dict[str, Any]
    files: dict[str, str]
    """Every file checked, by path, with its SHA-256."""
    signed: dict[str, str] = field(default_factory=dict)
    """When each signed file was signed."""
    layout: str = "tree"
    """``tree`` as a bucket holds it, or ``deposit`` as Zenodo holds it."""
    index: dict[str, Any] | None = None
    """The release's entry in its bucket's index; none for one outside a bucket."""
    ref: str | None = None
    """The git ref the release workflow ran from when it signed the manifest.

    A stand-in's manifest has none."""


Fetch = Callable[[str], bytes | None]


def local(base: Path) -> Fetch:
    """Return what reads a release's files from its folder."""

    def fetch(path: str) -> bytes | None:
        target = base / path
        return target.read_bytes() if target.is_file() else None

    return fetch


def _address(base: str) -> Fetch:
    import httpx

    client = httpx.Client(timeout=120, follow_redirects=True)

    def fetch(path: str) -> bytes | None:
        try:
            answer = client.get(base.rstrip("/") + "/" + path)
        except httpx.HTTPError as e:
            raise Failed(f"{base} could not be reached: {e}") from e
        if answer.status_code == 404:
            return None
        if answer.status_code == 451:
            raise Failed(f"{base} is withdrawn: {answer.text.strip()}")
        if answer.is_error:
            raise Failed(f"{base}/{path} answered {answer.status_code}")
        return answer.content

    return fetch


def _state() -> Path:
    home = os.environ.get("XDG_STATE_HOME")
    return (
        (Path(home) if home else Path.home() / ".local" / "state")
        / "riffle"
        / "release-indexes.json"
    )


def _json(data: bytes | None, name: str) -> Any:
    if data is None:
        raise Failed(f"{name} is missing")
    try:
        return json.loads(data)
    except ValueError as e:
        raise Failed(f"{name} is not JSON") from e


def _major(text: str) -> int:
    return int(str(text).split(".")[0])


def _signature(
    fetch: Fetch,
    name: str,
    data: bytes,
    verifier: Verifier,
    identity: Identity,
    *,
    attested: bool = False,
) -> tuple[str, str | None]:
    """Check a file's signature or attestation.

    Return when it was made, and the ref it was made at.
    """
    bundle = fetch(name + BUNDLE)
    if bundle is None:
        raise Failed(f"{name} is not signed: {name + BUNDLE} is missing")
    try:
        return (
            signing.checked(verifier, data, bundle, identity, attested=attested),
            signing.ref(bundle, identity.workflow),
        )
    except Unsigned as e:
        raise Failed(f"{name}'s signature does not hold: {e}") from e


def sums(text: bytes) -> dict[str, str]:
    """Read a SHA256SUMS file: each path with its digest."""
    found = {}
    for line in text.decode().splitlines():
        digest, _, path = line.partition("  ")
        if len(digest) != 64 or not path:
            raise Failed(
                f"SHA256SUMS has a line that is not a digest and a path: {line!r}"
            )
        found[path] = digest
    return found


def _contracted(raw: bytes | None) -> dict[str, Any]:
    """Return a manifest that this reader knows the contract of, and that meets it."""
    manifest: dict[str, Any] = _json(raw, MANIFEST)
    if _major(manifest.get("manifest_version", "0")) > MANIFEST_MAJOR:
        raise UpdateRequired(
            f"the manifest is of contract {manifest['manifest_version']}, newer than "
            f"this reader's {MANIFEST_MAJOR}; update Riffle to read it"
        )
    found = validation.problems(manifest, validation.MANIFEST)
    if found:
        raise Failed("the manifest does not meet its contract: " + "; ".join(found[:5]))
    return manifest


def _agreed(fetch: Fetch, manifest: Mapping[str, Any], raw: bytes) -> dict[str, str]:
    """Return what SHA256SUMS lists.

    It must list the manifest and agree with the manifest's digests.
    """
    listed_raw = fetch(SUMS)
    if listed_raw is None:
        raise Failed(f"{SUMS} is missing")
    listed = sums(listed_raw)
    if listed.get(MANIFEST) != hashing.sha256(raw):
        raise Failed(f"{SUMS} does not list this manifest")
    declared = {
        each["path"]: each["sha256"]
        for each in manifest["tables"] + manifest["other_files"]
    }
    declared |= {
        each["path"]: each["sha256"]
        for each in manifest.get("deposit", {}).get("archives", ())
    }
    for path, digest in declared.items():
        if listed.get(path) != digest:
            raise Failed(f"the manifest and {SUMS} disagree about {path}")
    return listed


def _present(
    path: str,
    digest: str,
    held: Mapping[str, bytes | None],
    within: Mapping[str, str],
    archives: Mapping[str, Any],
    deposit: bool,
) -> bool:
    """Say whether a listed file was checked.

    One its layout lets be absent was not; any other missing file is refused.
    """
    data = held[path]
    if data is not None:
        if hashing.sha256(data) != digest:
            raise Failed(f"{path} does not match its digest")
        return True
    if path in within:
        if within[path] != digest:
            raise Failed(f"{path} in its archive does not match its digest")
        return True
    if (path in archives and _covered(archives[path], held)) or (
        deposit and "/" in path
    ):
        return False
    raise Failed(f"{path} is missing")


def contents(fetch: Fetch) -> tuple[dict[str, Any], dict[str, str], str]:
    """Check a release's manifest and every file against SHA256SUMS, not its signatures.

    Returns:
        The manifest, every file checked with its digest, and the layout found.

    Raises:
        Failed: Something does not verify.
        UpdateRequired: The manifest is of a newer contract than this reader knows.
    """
    raw = fetch(MANIFEST)
    manifest = _contracted(raw)
    listed = _agreed(fetch, manifest, raw or b"")
    archives = {
        each["path"]: each for each in manifest.get("deposit", {}).get("archives", ())
    }
    held = {path: fetch(path) for path in listed}
    deposit = any(held[path] is not None for path in archives)
    within: dict[str, str] = {}
    for path, archive in archives.items():
        if held[path] is not None:
            within |= _archive(path, held[path] or b"", archive)
    checked = {
        path: digest
        for path, digest in listed.items()
        if _present(path, digest, held, within, archives, deposit)
    }
    return manifest, checked, "deposit" if deposit else "tree"


def _archive(path: str, data: bytes, declared: Mapping[str, Any]) -> dict[str, str]:
    if hashing.sha256(data) != declared["sha256"]:
        raise Failed(f"{path} does not match its digest")
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        inside = {
            name: hashing.sha256(archive.read(name)) for name in archive.namelist()
        }
    expected = {each["path"]: each["sha256"] for each in declared["members"]}
    if inside != expected:
        raise Failed(f"{path} does not hold the files its manifest lists")
    return inside


def _covered(archive: Mapping[str, Any], held: Mapping[str, bytes | None]) -> bool:
    return all(
        (data := held.get(member["path"])) is not None
        and hashing.sha256(data) == member["sha256"]
        for member in archive["members"]
    )


def _indexed(
    fetch: Fetch,
    manifest: Mapping[str, Any],
    raw: bytes,
    verifier: Verifier,
    trust: Mapping[str, Identity],
    seen: Path,
    base: str,
    now: datetime,
) -> dict[str, Any]:
    data = fetch(INDEX)
    held = _json(data, INDEX)
    _signature(fetch, INDEX, data or b"", verifier, trust["index"])
    if _major(held.get("index_version", "0")) > INDEX_MAJOR:
        raise UpdateRequired(
            f"the index is of contract {held['index_version']}, newer than this "
            "reader's"
        )
    found = validation.problems(held, validation.INDEX)
    if found:
        raise Failed("the index does not meet its contract: " + "; ".join(found[:5]))
    known = files.read_json(seen, {})
    if held["serial"] < known.get(base, 0):
        raise Failed(
            f"the index is serial {held['serial']}, older than serial {known[base]} "
            "seen before"
        )
    if times.parse(held["expires"]) <= now:
        raise Failed(f"the index expired at {held['expires']}; it is stale")
    entry: dict[str, Any] | None = next(
        (
            each
            for each in held["datasets"].get(manifest["dataset"], ())
            if each["version"] == manifest["version"]
        ),
        None,
    )
    if entry is None:
        raise Failed(
            f"the index does not list {manifest['dataset']} {manifest['version']}"
        )
    if entry["manifest_sha256"] != hashing.sha256(raw):
        raise Failed("the index names another manifest for this version")
    if "withdrawn" in entry:
        instead = (
            f"; read {entry['successor']} instead" if entry.get("successor") else ""
        )
        raise Failed(f"{manifest['version']} is withdrawn ({entry['reason']}){instead}")
    files.write_json(seen, known | {base: held["serial"]})
    return entry


def read(
    where: str | Path,
    *,
    verifier: Verifier | None = None,
    trust: Mapping[str, Identity] = TRUST,
    pinned: Mapping[str, int] | None = None,
    seen: Path | None = None,
    now: datetime | None = None,
) -> Release:
    """Read a release from its folder or its address, and verify every part of it.

    Args:
        where: The release's folder, or its address, such as
            ``https://data.riffle.gg/latest/catalog/0.20261202.0/``.
        verifier: What checks signatures; Sigstore's cosign when not given.
        trust: The identity each channel, and the index, must be signed by.
        pinned: The newest schema major this caller reads, by table.
        seen: Where the newest index serial seen per bucket is kept.
        now: The time the index's expiry is judged at.

    Raises:
        UpdateRequired: The release is of a contract, or a table of a schema, newer than
            the reader's.
        Failed: Anything does not verify.
    """
    text = str(where)
    remote = text.startswith(("https://", "http://"))
    fetch = _address(text) if remote else local(Path(text))
    verifier = verifier or Cosign()
    raw = fetch(MANIFEST) or b""
    manifest, checked, layout = contents(fetch)
    for table, major in (pinned or {}).items():
        if manifest["compatibility"].get(table, 0) > major:
            raise UpdateRequired(
                f"{table} is of schema major {manifest['compatibility'][table]}; this "
                f"reader knows {major}"
            )
    identity = trust[manifest["channel"]]
    made = {
        name: _signature(
            fetch,
            name,
            raw if name == MANIFEST else fetch(name) or b"",
            verifier,
            identity,
            attested=name == manifest["provenance"]["statement"],
        )
        for name in manifest["signatures"]
    }
    suffix = release_path(manifest).rstrip("/")
    base = text.rstrip("/")
    entry = None
    if base.endswith(suffix):
        root = base[: -len(suffix)].rstrip("/")
        at_root = _address(root) if remote else local(Path(root))
        entry = _indexed(
            at_root,
            manifest,
            raw,
            verifier,
            trust,
            seen or _state(),
            root,
            now or times.now(),
        )
    elif remote:
        raise Failed(
            f"{text} is not a release's address on a bucket, so its index cannot be "
            "checked"
        )
    signed = {name: at for name, (at, _v) in made.items()}
    return Release(manifest, checked, signed, layout, entry, made[MANIFEST][1])
