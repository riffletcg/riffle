"""Releases: a build's dataset at a version, signed, published, and verifiable by all.

    stage(build_id, dataset)
        copy a dataset from a build into a release folder: the rights gate, the
        difference from the version before, the version the compatibility rules choose,
        the descriptors, the checksums
    publish(release)
        sign it, deposit it at Zenodo when it is a deposit, upload it to its bucket, and
        list it in the signed index last
    publish_external(path)
        the same for a release made outside the build, such as the engine's behaviours,
        checked against the release it was built from
    read(url)
        verify a release from its folder or its address: the index, the signatures, the
        manifest's contract, and every file's digest

Reading and verifying a release needs only the standard library, and httpx for an
address, so ``read`` loads nothing that stages or publishes; those load on first use.
Every remote is behind a seam: ``channels`` for the buckets, ``zenodo`` for deposits,
and ``signing`` for signatures, each with a stand-in for tests and rehearsals.
"""

import importlib
from typing import Any

from riffle.releases.reading import Failed, Release, UpdateRequired, read

_LATER = {
    "Staged": "riffle.releases.staging",
    "Staging": "riffle.releases.staging",
    "Refused": "riffle.releases.staging",
    "stage": "riffle.releases.staging",
    "Published": "riffle.releases.publishing",
    "Publisher": "riffle.releases.publishing",
    "Abandoned": "riffle.releases.publishing",
    "publish": "riffle.releases.publishing",
    "publish_external": "riffle.releases.publishing",
}

__all__ = [
    "Abandoned",
    "Failed",
    "Published",
    "Publisher",
    "Refused",
    "Release",
    "Staged",
    "Staging",
    "UpdateRequired",
    "publish",
    "publish_external",
    "read",
    "stage",
]


def __getattr__(name: str) -> Any:
    if name in _LATER:
        return getattr(importlib.import_module(_LATER[name]), name)
    raise AttributeError(f"module {__name__!r} has no attribute {name!r}")
