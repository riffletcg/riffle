"""What the release tests share: the two days' store built twice in an image, a register, and stand-ins."""

import json
import os
import shutil
from dataclasses import dataclass
from datetime import UTC, datetime, timedelta
from functools import cache
from pathlib import Path
from typing import Any
from unittest import mock

import pyarrow as pa
import pyarrow.parquet as pq

from riffle import build
from riffle.build import export, manifests
from riffle.build.manifests import IMAGE
from riffle.captures import reading
from riffle.releases import channels, publishing, signing, staging
from riffle.releases.zenodo import StandIn, Zenodo
from tests.build import catalog
from tests.build.support import copied

DIGEST = "ab" * 32
IMAGE_NAME = f"ghcr.io/riffletcg/riffle@sha256:{DIGEST}"
COMMIT = "c0ffee" * 6 + "c0ff"
TAG = "v0.4.0"
CODE = {
    "repository": "ssh://github.com/riffletcg/riffle.git",
    "commit": COMMIT,
    "tag": TAG,
    "version": "0.4.0",
}
"""The code a release test's builds name: a tagged commit, published where the release says."""
PLATFORM = {"os": "Linux", "arch": "x86_64", "kernel": "6.8.0"}
CURATION = Path(__file__).resolve().parents[3] / "curation"
WIZARDS = (
    "Riffle is unofficial Fan Content permitted under the Fan Content Policy. Not approved/endorsed by "
    "Wizards. Portions of the materials used are property of Wizards of the Coast. ©Wizards of the Coast LLC."
)
REGISTER: dict[str, dict[str, Any]] = {
    "scryfall": {
        "source": "scryfall",
        "id": "scryfall-2026-11-04",
        "redistribute": "yes",
        "show": "yes",
        "public": "yes",
        "attribution": "Card data and images courtesy of Scryfall.",
        "attribution_url": "https://scryfall.com/",
        "used_under": "Scryfall's API terms, for free Magic software, research, and community content",
        "notices": [WIZARDS],
    },
    "mtgjson": {
        "source": "mtgjson",
        "id": "mtgjson-2026-11-04",
        "redistribute": "yes",
        "show": "yes",
        "public": "yes",
        "attribution": "Identifiers and sealed products from MTGJSON.",
        "attribution_url": "https://mtgjson.com/",
        "used_under": "the MIT licence, and its providers' terms",
        "notices": [WIZARDS],
    },
    "cardmarket": {
        "source": "cardmarket",
        "id": "cardmarket-2026-11-04",
        "redistribute": "no",
        "show": "yes",
    },
}
"""What the terms of Magic's catalog sources allow, as the register would record them."""
DESCRIPTION = """
version = 1
title = "Riffle {dataset}"
summary = "The {dataset} dataset of Riffle, with one permanent id per thing."
creators = [{{ "family-names" = "Keltz", "given-names" = "Brandon M." }}]
keywords = ["trading card games", "open data"]
licence = "CC-BY-4.0"
cadence = "every build, and quarterly as a deposit"
contact = "the issue tracker at https://github.com/riffletcg/riffle/issues"
caveats = ["Retired rows are kept, with the time they were retired."]
"""
TRUST = {name: signing.Identity(signing.WORKFLOW) for name in ("latest", "deposit", "private", "index")}


@cache
def days() -> tuple[Path, str, str]:
    """Build the two days' store in an image at a tag: the first day alone, then both; read, never changed."""
    root = copied(catalog.STORE, "riffle-release-days-")
    evening = catalog.FIRST + timedelta(hours=12)
    with mock.patch.dict(os.environ, {IMAGE: IMAGE_NAME}), mock.patch.object(manifests, "code", lambda: CODE):
        first = build.build(["catalog"], root=root, until=evening, clock=lambda: evening)
        second = build.build(["catalog"], root=root, clock=lambda: catalog.SECOND + timedelta(hours=2))
    return root, first.id, second.id


def attempts(root: Path):
    """Return the attempt log of a source in a data directory, as staging asks for it."""
    return lambda source: reading.attempts(source, root=root)


def curated(folder: Path, *datasets: str) -> Path:
    """Copy the checkout's curation with a description for each dataset named."""
    shutil.copytree(CURATION, folder)
    for dataset in datasets:
        (folder / "datasets").mkdir(exist_ok=True)
        (folder / "datasets" / f"{dataset}.toml").write_text(DESCRIPTION.format(dataset=dataset))
    return folder


class Clock:
    """A clock a test moves by hand."""

    def __init__(self, at: datetime) -> None:
        self.at = at

    def __call__(self) -> datetime:
        return self.at


@dataclass
class Here:
    """A data directory with the two builds, the buckets, and the stand-ins for one test."""

    root: Path
    curated: Path
    first: str
    second: str
    publisher: publishing.Publisher
    clock: Clock
    deposits: StandIn

    @property
    def public(self) -> Path:
        return self.root / "buckets" / "public"

    def stage(self, which: str, dataset: str = "catalog", **given: Any) -> staging.Staging:
        given.setdefault("register", REGISTER)
        return staging.stage(
            which,
            dataset,
            attempts=attempts(self.root),
            root=self.root,
            curated=self.curated,
            clock=self.clock,
            **given,
        )


def here(tmp_path: Path, monkeypatch) -> Here:
    """Set up one test's data directory, buckets, signer, and Zenodo, all local."""
    source, first, second = days()
    root = tmp_path / "data"
    shutil.copytree(source, root, symlinks=True)
    clock = Clock(catalog.SECOND + timedelta(hours=3))
    signer = signing.StandIn(TRUST["latest"], clock=clock)
    deposits = StandIn(tmp_path / "zenodo")
    publisher = publishing.Publisher(
        public=channels.Folder(root / "buckets" / "public", channels.locks(["catalog", "metagame"]), clock),
        private=channels.Folder(root / "buckets" / "private", {"": 7}, clock),
        signer=signer,
        verifier=signer,
        trust=TRUST,
        zenodo=Zenodo(deposits.base, deposits.token, transport=deposits),
        clock=clock,
    )
    return Here(
        root,
        curated(tmp_path / "curation", "catalog", "metagame", "behaviours"),
        first,
        second,
        publisher,
        clock,
        deposits,
    )


def synthetic(
    root: Path,
    dataset: str,
    tables: dict[str, tuple[list[dict[str, Any]], pa.Schema, list[str]]],
    inputs: list[dict[str, str]],
    at: datetime,
) -> str:
    """Keep a build of a dataset made by hand: its tables, which sources feed each, and its inputs.

    Args:
        root: The data directory.
        dataset: The dataset.
        tables: Each table's rows, its schema (with its key in the metadata), and the sources that feed it.
        inputs: The captures the build read.
        at: When the build ran.
    """
    name = f"{at:%Y%m%dT%H%M%SZ}-abc1234"
    folder = root / "builds" / name
    (folder / dataset).mkdir(parents=True)
    written, nodes, parents, sources = [], {}, {}, {}
    for table, (rows, schema, fed) in tables.items():
        held = pa.Table.from_pylist(rows, schema=schema)
        path = folder / dataset / f"{table}.parquet"
        pq.write_table(held, path, **export.SETTINGS)
        written.append(
            {
                "dataset": dataset,
                "table": table,
                "path": f"{dataset}/{table}.parquet",
                "rows": held.num_rows,
                "bytes": path.stat().st_size,
                "sha256": "0" * 64,
                "content_sha256": export.content(held),
                "schema_version": 1,
            }
        )
        node = f"model.riffle.{table}"
        nodes[node] = {"name": table, "resource_type": "model", "config": {"meta": {"dataset": dataset}}}
        parents[node] = [f"source.riffle.{source}.feed" for source in fed]
        for source in fed:
            sources[f"source.riffle.{source}.feed"] = {"source_name": source}
            parents[f"source.riffle.{source}.feed"] = []
    manifest = {
        "schema_version": 1,
        "build_id": name,
        "created": at.astimezone(UTC).isoformat().replace("+00:00", "Z"),
        "code": CODE,
        "engine": {"python": "3.12"},
        "environment": {"image": IMAGE_NAME, "threads": 1, "platform": PLATFORM, "lockfile_sha256": DIGEST},
        "parquet": export.SETTINGS,
        "curation": {"commit": None},
        "inputs": inputs,
        "tables": written,
        "quality": {},
    }
    (folder / "manifest.json").write_text(json.dumps(manifest))
    (folder / "dbt").mkdir()
    (folder / "dbt" / "manifest.json").write_text(
        json.dumps({"nodes": nodes, "sources": sources, "parent_map": parents})
    )
    return name


def schema(key: list[str], **columns: pa.DataType) -> pa.Schema:
    """Return a table's schema, every column Riffle's, with its key."""
    return pa.schema(
        [pa.field(name, kind, metadata={"origin": "riffle"}) for name, kind in columns.items()],
        metadata={"key": json.dumps(key), "schema_version": "1", "description": "A row made by hand."},
    )
