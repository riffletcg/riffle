"""Publishing a staged release: signed, uploaded, and listed in the signed index last.

The steps, in order, each of which can be run again after a failure and does nothing twice:

    verify    every digest recomputed against SHA256SUMS and the manifest; a mismatch refuses
    sign      manifest.json and SHA256SUMS signed, each bundle checked against the identity
              the channel is signed by
    deposit   (a deposit) the deposit's files uploaded to its Zenodo draft
    record    (a deposit) the Zenodo record published, which gives the DOI for good
    upload    the release's files put under its prefix in the bucket
    index     the bucket's index read and checked, the version listed, signed, and put last
    prune     (latest) versions past the newest seven whose lock has ended dropped from the
              index, then their files removed

A deposit that fails before its record is published is abandoned: its draft is deleted with
its reserved DOI, and the staged version is set aside, so a new version must be staged and
nothing has been listed. Once the record is published, a failure is retried until the upload
and the index are done; neither lists a deposit without its DOI.
"""

import contextlib
import functools
import hashlib
import json
import tempfile
from collections.abc import Callable, Mapping
from dataclasses import dataclass, field
from datetime import datetime
from pathlib import Path
from typing import Any

from riffle.common import files, hashing, times
from riffle.common.errors import RiffleError
from riffle.releases import descriptors, index, reading, staging
from riffle.releases.channels import Channel, Refused
from riffle.releases.signing import TRUST, Identity, Signer, Unsigned, Verifier, bundle_name
from riffle.releases.staging import Staged
from riffle.releases.zenodo import Zenodo

LATEST_STEPS = ("verify", "sign", "upload", "index", "prune")
DEPOSIT_STEPS = ("verify", "sign", "deposit", "record", "upload", "index")
PRIVATE_STEPS = ("verify", "sign", "upload", "index")
BEFORE_RECORD = frozenset({"verify", "sign", "deposit"})


class Abandoned(RiffleError):
    """A deposit failed before its record was published, and was set aside."""


@dataclass(frozen=True)
class Publisher:
    """Where and how releases are published: the buckets, the signer, and Zenodo for deposits."""

    public: Channel
    private: Channel
    signer: Signer
    verifier: Verifier
    trust: Mapping[str, Identity] = field(default_factory=lambda: dict(TRUST))
    zenodo: Zenodo | None = None
    clock: Callable[[], datetime] = times.now

    def channel(self, name: str) -> Channel:
        return self.private if name == staging.PRIVATE_CHANNEL else self.public


@dataclass(frozen=True)
class Published:
    """A release as published: where it is, its DOI for a deposit, and the index that lists it."""

    dataset: str
    version: str
    channel: str
    path: str
    doi: str | None
    serial: int


def sidecar(release: Staged) -> Path:
    """Return the file that says which Zenodo draft a staged deposit has, and whether it is published."""
    return release.path.parent / f"{release.version}{staging.DEPOSIT}"


def _signed(release: Staged, publisher: Publisher, identity: Identity) -> None:
    for name in (staging.NAME, staging.SUMS):
        target, bundle = release.path / name, release.path / bundle_name(name)
        if bundle.exists():
            try:
                publisher.verifier.verify(target.read_bytes(), bundle.read_bytes(), identity)
            except Unsigned:
                bundle.unlink()
        if not bundle.exists():
            made = publisher.signer.sign(target)
            publisher.verifier.verify(target.read_bytes(), made, identity)
            files.atomic_write(bundle, made)


def _tree(release: Staged, manifest: Mapping[str, Any]) -> dict[str, Path]:
    """Return the files a bucket holds: all of them but the deposit's archives."""
    archives = {each["path"] for each in manifest.get("deposit", {}).get("archives", ())}
    return {
        path.relative_to(release.path).as_posix(): path
        for path in sorted(release.path.rglob("*"))
        if path.is_file() and path.relative_to(release.path).as_posix() not in archives
    }


def _flat(release: Staged, manifest: Mapping[str, Any]) -> dict[str, Path]:
    """Return the files a deposit holds: the top-level files and the archives, with no table copies."""
    tables = {each["path"] for each in manifest["tables"]} | {
        f"{each['table']}.csv" for each in manifest["tables"]
    }
    return {
        path.name: path
        for path in sorted(release.path.iterdir())
        if path.is_file() and path.name not in tables
    }


def _indexed(
    publisher: Publisher, channel: Channel, change: Callable[[dict[str, Any]], dict[str, Any]]
) -> int:
    """Change the bucket's index, sign it, and put its bundle and then it; return its serial."""
    held = channel.get(index.NAME)
    if held is None:
        current = index.empty()
    else:
        bundle = channel.get(bundle_name(index.NAME))
        if bundle is None:
            raise Unsigned("the bucket's index has no signature beside it")
        publisher.verifier.verify(held, bundle, publisher.trust["index"])
        current = json.loads(held)
    changed = change(current)
    if changed == current and held is not None:
        return current["serial"]
    fresh = index.signed(changed, publisher.clock())
    with tempfile.TemporaryDirectory(prefix="riffle-index-") as scratch:
        written = Path(scratch) / index.NAME
        files.write_json(written, fresh)
        made = publisher.signer.sign(written)
        publisher.verifier.verify(written.read_bytes(), made, publisher.trust["index"])
        channel.put(bundle_name(index.NAME), made)
        channel.put(index.NAME, written.read_bytes())
    return fresh["serial"]


def _prune(publisher: Publisher, channel: Channel, dataset: str) -> None:
    """Drop the expired ``latest`` versions from the index, then remove every unlisted one's files."""
    held = channel.get(index.NAME)
    listed = json.loads(held) if held else index.empty()
    gone = index.expired(listed, dataset, publisher.clock())
    if gone:
        _indexed(publisher, channel, functools.partial(index.without, dataset=dataset, gone=gone))
        listed = index.without(listed, dataset, gone)
    keep = {each["version"] for each in listed["datasets"].get(dataset, ())}
    for path in channel.list(f"latest/{dataset}/"):
        if path.split("/")[2] not in keep:
            # A version still locked is removed by a later prune, once its lock ends.
            with contextlib.suppress(Refused):
                channel.delete(path)


def abandon(release: Staged, zenodo: Zenodo | None) -> None:
    """Delete a deposit's draft and its reserved DOI, and set the staged version aside."""
    held = files.read_json(sidecar(release)) or {}
    unpublished = held.get("draft") and not held.get("published")
    if zenodo is not None and unpublished and zenodo.published(held["draft"]) is False:
        zenodo.discard(held["draft"])
    sidecar(release).unlink(missing_ok=True)
    staging.discard(release)


def loaded(path: Path) -> Staged:
    """Return the staged release in a folder."""
    held = files.read_json(path / staging.NAME)
    if not isinstance(held, dict):
        raise RiffleError(f"{path} is not a staged release")
    return Staged(held["dataset"], held["version"], held["channel"], path)


def publish(
    release: Staged | Path, publisher: Publisher, *, after: Callable[[str], None] = lambda _v: None
) -> Published:
    """Publish a staged release, step by step; ``after`` is told each step as it ends.

    Raises:
        Abandoned: A deposit failed before its record was published; stage a new version.
        RiffleError: A step failed; publishing again resumes where it stopped.
    """
    staged = release if isinstance(release, Staged) else loaded(release)
    manifest = files.read_json(staged.path / staging.NAME)
    steps = {"deposit": DEPOSIT_STEPS, "private": PRIVATE_STEPS}.get(staged.channel, LATEST_STEPS)
    channel = publisher.channel(staged.channel)
    identity = publisher.trust[staged.channel]
    prefix = descriptors.where(manifest)
    doi = manifest.get("doi")
    serial = 0
    step = ""
    try:
        for step in steps:
            if step == "verify":
                reading.contents(
                    lambda path: (staged.path / path).read_bytes() if (staged.path / path).is_file() else None
                )
            elif step == "sign":
                _signed(staged, publisher, identity)
            elif step == "deposit":
                _uploaded(staged, publisher, manifest)
            elif step == "record":
                _recorded(staged, publisher)
            elif step == "upload":
                for path, found in _tree(staged, manifest).items():
                    channel.put(prefix + path, found.read_bytes())
            elif step == "index":
                raw = (staged.path / staging.NAME).read_bytes()
                size = sum(found.stat().st_size for found in _tree(staged, manifest).values())
                entry = index.entry(manifest, hashing.sha256(raw), prefix + staging.NAME, size)
                serial = _indexed(
                    publisher, channel, functools.partial(index.listed, new=entry, dataset=staged.dataset)
                )
            elif step == "prune":
                _prune(publisher, channel, staged.dataset)
            after(step)
    except BaseException as e:
        if (
            staged.channel == "deposit"
            and step in BEFORE_RECORD
            and not (files.read_json(sidecar(staged)) or {}).get("published")
        ):
            abandon(staged, publisher.zenodo)
            raise Abandoned(
                f"{staged.dataset} {staged.version} failed at {step} before its record was published, "
                f"so its draft and DOI were discarded; stage a new version ({e})"
            ) from e
        raise
    return Published(staged.dataset, staged.version, staged.channel, prefix, doi, serial)


def _uploaded(staged: Staged, publisher: Publisher, manifest: Mapping[str, Any]) -> None:
    if publisher.zenodo is None:
        raise RiffleError("a deposit needs Zenodo, and none is set up")
    held = files.read_json(sidecar(staged))
    have = publisher.zenodo.uploaded(held["draft"])
    for name, found in _flat(staged, manifest).items():
        data = found.read_bytes()
        if have.get(name) != hashlib.md5(data).hexdigest():
            publisher.zenodo.upload(held["draft"], name, data)


def _recorded(staged: Staged, publisher: Publisher) -> None:
    if publisher.zenodo is None:
        raise RiffleError("a deposit needs Zenodo, and none is set up")
    path = sidecar(staged)
    held = files.read_json(path)
    if not held.get("published"):
        if not publisher.zenodo.published(held["draft"]):
            publisher.zenodo.publish(held["draft"])
        files.write_json(path, held | {"published": True})


def publish_external(
    path: Path,
    publisher: Publisher,
    *,
    root: Path | None = None,
    curated: Path | None = None,
    after: Callable[[str], None] = lambda _v: None,
) -> Published:
    """Stage a release made outside the platform's build, such as the engine's behaviours, and publish it.

    Raises:
        staging.Refused: It names a release it was built from that is not here, or not as named.
    """
    return publish(
        staging.external(path, root=root, curated=curated, clock=publisher.clock), publisher, after=after
    )
