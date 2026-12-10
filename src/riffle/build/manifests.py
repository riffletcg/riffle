"""The build manifest: what a build read and made, what ran it, and how it was judged.

The manifest is one JSON file in the build's folder, of the shape the schema in the
repository's ``contracts`` folder gives. It names the captures by identity, the code by
its full commit and the tag at it, the engine by its versions, the machine by its
platform and the lockfile's digest, and the writer by its settings, so the same build
can be made again and compared, and a release can name its code without asking git; and
it holds each table's size and two digests, and for each dataset what the quality gates
found and which build the dataset is read from once this one is done. It names private
inputs, so it is never part of a release.
"""

import platform
import subprocess
from collections.abc import Mapping, Sequence
from datetime import datetime
from importlib import metadata
from pathlib import Path
from typing import Any
from urllib.parse import urlsplit

from riffle.build import export, inputs
from riffle.build.export import Table
from riffle.build.parsing import Parsed
from riffle.build.project import THREADS
from riffle.build.quality import Judged
from riffle.common import files, hashing, times, version
from riffle.common.errors import Unreadable
from riffle.curation import reading

NAME = "manifest.json"
VERSION = 1
ENGINE = ("duckdb", "pyarrow", "dbt-core", "dbt-duckdb")
IMAGE = "RIFFLE_IMAGE"
"""The environment variable a container image names itself in, by digest."""
HERE = Path(__file__).resolve()
LOCKFILE = HERE.parents[3] / "uv.lock"
"""The lockfile of the checkout the build runs from; an installed wheel has none."""


def _git(folder: Path, *words: str) -> str:
    """Ask git one thing about a folder; empty outside a checkout or without git."""
    try:
        done = subprocess.run(
            ["git", "-C", str(folder), *words],
            capture_output=True,
            text=True,
            timeout=30,
            check=True,
        )
    except (OSError, subprocess.SubprocessError):
        return ""
    return done.stdout.strip()


def commit(folder: Path = HERE.parent) -> str:
    """Return the short commit of a folder's checkout; empty when it is in none."""
    return _git(folder, "rev-parse", "--short=7", "HEAD")


def _repository(folder: Path) -> str | None:
    """Return where a folder's checkout is published.

    The address has no name or key in it.
    """
    address = _git(folder, "remote", "get-url", "origin")
    host, colon, path = address.partition(":")
    if colon and "://" not in address:
        # The short form git takes for ssh: user@host:path.
        address = f"ssh://{host}/{path}"
    parts = urlsplit(address)
    place = (parts.hostname or "") + (f":{parts.port}" if parts.port else "")
    return parts._replace(netloc=place).geturl() or None


def _checkout(folder: Path) -> dict[str, Any]:
    """Return where a folder's checkout is published and its full commit."""
    return {
        "repository": _repository(folder),
        "commit": _git(folder, "rev-parse", "HEAD") or None,
    }


def code(folder: Path = HERE.parent) -> dict[str, Any]:
    """Return the code a build runs: its checkout, its commit's tag, and its version."""
    tag = _git(folder, "describe", "--tags", "--exact-match", "HEAD") or None
    return _checkout(folder) | {"tag": tag, "version": version()}


def engine() -> dict[str, str]:
    """Return the versions of everything that decides a file's bytes."""
    return {"python": platform.python_version()} | {
        name: metadata.version(name) for name in ENGINE
    }


def environment(image: str | None) -> dict[str, Any]:
    """Return where a build runs: image, threads, platform, and lockfile digest."""
    return {
        "image": image or None,
        "threads": THREADS,
        "platform": {
            "os": platform.system(),
            "arch": platform.machine(),
            "kernel": platform.release(),
        },
        "lockfile_sha256": hashing.sha256(LOCKFILE) if LOCKFILE.is_file() else None,
    }


def curated(root: Path | None = None) -> dict[str, Any]:
    """Return the curation a build read: its checkout's commit and its files' digest."""
    folder = reading.folder(root)
    held = {
        str(path.relative_to(folder)): hashing.sha256(path)
        for path in sorted(folder.rglob("*"))
        if path.is_file()
    }
    return _checkout(folder) | {"sha256": hashing.sha256(hashing.canonical(held))}


def written(
    build: str,
    created: datetime,
    image: str | None,
    curation: Mapping[str, Any],
    parsed: Sequence[Parsed],
    tables: Sequence[Table],
    judged: Mapping[str, Judged],
    current: Mapping[str, str | None],
    matching: Sequence[Mapping[str, Any]],
    notices: Sequence[str],
) -> dict[str, Any]:
    """Say what a build read, what ran it, what it made, and how it was judged.

    Args:
        build: The build's id.
        created: When the build started.
        image: The container image the build runs in, by digest; none outside one.
        curation: Which curation the build read.
        parsed: The captures the build read, each with its parsed form.
        tables: The tables the build made.
        judged: What the quality gates came to, by dataset.
        current: The build each dataset is read from once this build is done.
        matching: How well each other source's ids were matched.
        notices: What changed in the shape of a capture against the one before it.
    """
    return {
        "schema_version": VERSION,
        "build_id": build,
        "created": times.stamp(created),
        "code": code(),
        "engine": engine(),
        "environment": environment(image),
        "parquet": export.SETTINGS,
        "curation": dict(curation),
        "inputs": [
            inputs.written(each.capture) | {"shape": each.shape} for each in parsed
        ],
        "tables": [
            {
                "dataset": each.dataset,
                "table": each.table,
                "path": each.path,
                "rows": each.rows,
                "bytes": each.bytes,
                "sha256": each.sha256,
                "content_sha256": each.content_sha256,
                "schema_version": each.schema_version,
            }
            for each in tables
        ],
        "quality": {
            dataset: each.written() | {"current": current.get(dataset)}
            for dataset, each in sorted(judged.items())
        },
        "matching": [dict(each) for each in matching],
        "notices": list(notices),
    }


def read(path: Path) -> dict[str, Any]:
    """Read a build's manifest.

    Raises:
        Unreadable: The file is not a manifest of the version this code reads.
    """
    found = files.read_json(path)
    if not isinstance(found, dict) or found.get("schema_version") != VERSION:
        raise Unreadable(path, f"is not a build manifest of version {VERSION}")
    return found
