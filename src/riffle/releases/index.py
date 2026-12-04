"""The release index: every version a bucket holds, the newest per channel, signed.

``index.json`` sits at a bucket's root with its bundle beside it. It is written after a
version's files are in place, so it never lists a version that is not whole, and an entry
on the deposit channel always carries its DOI. Each signing raises ``serial`` by one and
sets ``expires`` seven days on, so a reader can refuse an index older than one it has seen,
or one nobody has re-signed in a week. A withdrawn version keeps its entry, marked, with
its reason and its successor.

The ``latest`` channel keeps the newest seven versions of each dataset. An older one leaves
the index once the bucket's lock on it has ended, and its files are removed after that.
"""

import json
from collections.abc import Mapping
from datetime import datetime, timedelta
from typing import Any

from riffle.common import times
from riffle.releases import validation, versions

NAME = "index.json"
VERSION = "1.0.0"
EXPIRES = timedelta(days=7)
KEEP = 7
LOCK = timedelta(days=7)
CHANNELS = ("latest", "deposit", "private")


def empty() -> dict[str, Any]:
    """Return the index of a bucket that holds nothing yet; its first signing makes it serial 1."""
    return {
        "index_version": VERSION,
        "updated": "",
        "serial": 0,
        "expires": "",
        "current": {},
        "datasets": {},
    }


def entry(manifest: Mapping[str, Any], manifest_sha256: str, url: str, size: int) -> dict[str, Any]:
    """Return a version's entry from its manifest."""
    held: dict[str, Any] = {
        "version": manifest["version"],
        "channel": manifest["channel"],
        "created": manifest["created"],
        "bytes": size,
        "manifest_url": url,
        "manifest_sha256": manifest_sha256,
    }
    if manifest.get("doi"):
        held["doi"] = manifest["doi"]
    if manifest.get("built_from"):
        held["built_from"] = manifest["built_from"]
    return held


def find(index: Mapping[str, Any], dataset: str, version: str) -> dict[str, Any] | None:
    """Return a version's entry; none when the index does not list it."""
    return next((each for each in index["datasets"].get(dataset, ()) if each["version"] == version), None)


def _current(entries: list[dict[str, Any]]) -> dict[str, str]:
    live = [each for each in entries if "withdrawn" not in each]
    newest: dict[str, str] = {}
    for each in sorted(live, key=lambda each: versions.parse(each["version"])):
        newest[each["channel"]] = each["version"]
        if each["channel"] == "deposit":
            newest["latest"] = each["version"]
    return newest


def signed(index: Mapping[str, Any], clock: datetime) -> dict[str, Any]:
    """Return an index ready to sign: its serial raised, its times set, and its current versions."""
    held = json.loads(json.dumps(index))
    held["serial"] += 1
    held["updated"] = times.stamp(clock)
    held["expires"] = times.stamp(clock + EXPIRES)
    held["current"] = {dataset: _current(entries) for dataset, entries in sorted(held["datasets"].items())}
    validation.check(held, validation.INDEX)
    return held


def listed(index: Mapping[str, Any], new: Mapping[str, Any], dataset: str) -> dict[str, Any]:
    """Return an index that lists a version, unchanged when it lists it already."""
    held = json.loads(json.dumps(index))
    entries = held["datasets"].setdefault(dataset, [])
    if not any(each["version"] == new["version"] and each["channel"] == new["channel"] for each in entries):
        entries.append(dict(new))
        entries.sort(key=lambda each: versions.parse(each["version"]))
    return held


def expired(index: Mapping[str, Any], dataset: str, now: datetime) -> list[str]:
    """Return the ``latest`` versions of a dataset past the newest seven whose lock has ended."""
    kept = [each for each in index["datasets"].get(dataset, ()) if each["channel"] == "latest"]
    kept.sort(key=lambda each: versions.parse(each["version"]))
    return [each["version"] for each in kept[:-KEEP] if times.parse(each["created"]) + LOCK <= now]


def without(index: Mapping[str, Any], dataset: str, gone: list[str]) -> dict[str, Any]:
    """Return an index that no longer lists some versions of a dataset."""
    held = json.loads(json.dumps(index))
    held["datasets"][dataset] = [
        each for each in held["datasets"].get(dataset, ()) if each["version"] not in gone
    ]
    return held


def withdrawn(
    index: Mapping[str, Any], dataset: str, version: str, reason: str, successor: str, at: datetime
) -> dict[str, Any]:
    """Return an index that marks a version withdrawn, with why and what replaces it."""
    held = json.loads(json.dumps(index))
    for each in held["datasets"].get(dataset, ()):
        if each["version"] == version:
            each |= {"withdrawn": times.stamp(at), "reason": reason, "successor": successor}
    return held
