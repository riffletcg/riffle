"""Staging a release: a build's dataset, gated, described, and checksummed in a folder.

A staged release is a folder under the data directory's ``releases``, the public
channels' at ``<dataset>/<version>/`` and the private channel's at
``private/<dataset>/<version>/``, written whole under a temporary name and renamed into
place. It holds:

    <table>.parquet, schema/<table>.json
        each table as the build wrote it, and its Arrow schema
    <table>.csv
        beside a flat table of fewer than 100,000 rows
    items/, sets/, lists/, events/
        each item's, set's, list's, and event's rows, for the edge; an item's prices are
        its printings' newest day
    manifest.json, SHA256SUMS
        what the release is, and the digest of every other file
    README.md, datasheet.md, CITATION.cff, croissant.json,
    datapackage.json, provenance.intoto.json
    diff.json, CHANGELOG.md
        the difference from the version before, in the channel
    <table>.zip
        for a deposit, one deterministic archive per table

The rights gate splits the dataset's tables between the public channel, the private
channel, nothing named (a source kept internal), and refused. A publisher's rules text
is kept only where its source's register row allows it (``texts``). A table that names a
person (a handle, a user id, an address) is refused too, but in a dataset released from
the private build's tables (``PRIVATE_DATASETS``), which goes to the private channel
alone. A table holding rows built from data people chose to share (``basis =
consented``) keeps only the cells drawn from enough contributors, none holding too large
a share, whose change since the version before comes from enough of them.

The version is chosen by the compatibility rules from the difference. For a deposit, the
draft and its DOI are reserved at Zenodo before anything is checksummed, so every file
that names the DOI is covered by the checksums and later by the signatures. A folder
that would hold a picture is refused before the checksums are written, and nothing is
staged.
"""

import json
import os
import re
import shutil
import zipfile
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass, field
from datetime import date, datetime
from pathlib import Path
from typing import Any

import pyarrow as pa
import pyarrow.csv as pcsv
import pyarrow.parquet as pq

import riffle.build as build
import riffle.curation as curation
from riffle.build import contracts, export
from riffle.common import files, hashing, times
from riffle.common.errors import RiffleError, Unreadable
from riffle.pictures import refuse
from riffle.releases import (
    coverage,
    descriptors,
    diff,
    rights,
    rowgate,
    texts,
    validation,
    versions,
)
from riffle.releases.signing import TRUST, bundle_name
from riffle.releases.zenodo import Zenodo

NAME = "manifest.json"
SUMS = "SHA256SUMS"
PROVENANCE = "provenance.intoto.json"
DIFF = "diff.json"
CHANGES = "CHANGELOG.md"
DEPOSIT = ".deposit.json"
MANIFEST_VERSION = "2.0.0"
CSV_ROWS = 100_000
GROUPS = {
    "item_id": "items",
    "set_id": "sets",
    "list_id": "lists",
    "event_id": "events",
}
ITEM, PRODUCT = "item_id", "product_id"
CATALOG, PRINTINGS = "catalog", "printings"
NEWEST = {"prices": "date", "graded_prices": "date"}
"""Tables whose rows an item's file holds for each product's newest day only, by the
column that dates a row; the table's own file keeps every day. Which days a card page
shows is the owner's choice, made here."""
PERSONAL = frozenset({"handle", "user_id", "email"})
BASIS, CONTRIBUTORS, TOP_SHARE = "basis", "contributors", "top_share"
PUBLIC_CHANNELS = ("latest", "deposit")
PRIVATE_CHANNEL = "private"
PRIVATE_DATASETS = {"players": ("players", "player_sources")}
"""Datasets released from tables of the private build, each by its tables: to the
private channel alone, for the service, so they may name a person."""
DISCARDED = ".discarded"


class Refused(RiffleError):
    """A release cannot be staged as asked."""


@dataclass(frozen=True)
class Staged:
    """One staged release: its dataset, version, channel, and folder."""

    dataset: str
    version: str
    channel: str
    path: Path


@dataclass(frozen=True)
class Staging:
    """What staging a dataset made and what it held back."""

    staged: tuple[Staged, ...]
    refused: Mapping[str, str] = field(default_factory=dict)
    """Each refused table, with why, naming the source."""
    left_out: tuple[str, ...] = ()
    """Tables fed by a source kept internal, which no release names."""
    registered: bool = True
    """Whether a register was read; if not, all that needs permission is refused."""


@dataclass
class _Plan:
    """What one release is made from."""

    dataset: str
    channel: str
    build_id: str
    created: str
    day: date
    environment: dict[str, Any]
    tables: dict[str, Path | pa.Table]
    fed: dict[str, frozenset[str]]
    inputs: list[dict[str, Any]] = field(default_factory=list)
    coverage: dict[str, Any] = field(
        default_factory=lambda: {"feeds": [], "excluded": []}
    )
    permissions: list[dict[str, Any]] = field(default_factory=list)
    attributions: list[dict[str, Any]] = field(default_factory=list)
    built_from: list[dict[str, Any]] = field(default_factory=list)
    documents: dict[str, bytes] = field(default_factory=dict)
    products: dict[str, str] = field(default_factory=dict)
    """The item each product is a printing of, from the build's catalog."""
    unnamed: int = 0
    """How many of the build's inputs the release does not name."""


def home(dataset: str, channel: str, root: Path | None = None) -> Path:
    """Return the folder a dataset's releases in a channel are staged in."""
    base = files.layout(root).releases
    return (
        base / PRIVATE_CHANNEL / dataset
        if channel == PRIVATE_CHANNEL
        else base / dataset
    )


def staged(
    dataset: str, channels: Iterable[str], root: Path | None = None
) -> list[tuple[versions.Version, Path]]:
    """Return a dataset's staged releases in some channels, oldest first."""
    wanted = set(channels)
    found = []
    for folder in {home(dataset, channel, root) for channel in wanted}:
        for path in folder.glob("*/" + NAME) if folder.is_dir() else ():
            held = files.read_json(path)
            if held["channel"] in wanted:
                found.append((versions.parse(held["version"]), path.parent))
    return sorted(found)


def _taken(dataset: str, channel: str, root: Path | None) -> list[versions.Version]:
    folder = home(dataset, channel, root)
    names = (
        (path.name.removesuffix(DISCARDED) for path in folder.iterdir())
        if folder.is_dir()
        else ()
    )
    return [versions.parse(name) for name in names if versions.FORM.fullmatch(name)]


def _public(address: str | None) -> str:
    """Return a repository's address as a reader opens it: https, without .git."""
    held = re.sub(
        r"^ssh://(?:[^@/]+@)?([^/:]+)(?::\d+)?/", r"https://\1/", address or ""
    )
    return held.removesuffix(".git")


def environment(built: Mapping[str, Any]) -> dict[str, Any]:
    """Return a release's environment from its build's manifest.

    Raises:
        Refused: The build ran outside a container image or a checkout, or its code is
            at no tag.
    """
    ran, code = built["environment"], built["code"]
    if not ran["image"]:
        raise Refused(
            f"build {built['build_id']} ran outside a container image; a release names "
            "its image"
        )
    if not code["commit"]:
        raise Refused(
            f"build {built['build_id']} ran outside a checkout; a release names its "
            "commit"
        )
    if not code["tag"]:
        raise Refused(
            f"no tag points at the build's commit {code['commit']}; a release names "
            "its tag"
        )
    held = {
        "image": ran["image"],
        "threads": ran["threads"],
        "platform": dict(ran["platform"]),
        "engines": dict(built["engine"]),
        "parquet": dict(built["parquet"]),
        "code": {
            "repository": _public(code["repository"]),
            "tag": code["tag"],
            "commit": code["commit"],
        },
    }
    if ran["lockfile_sha256"]:
        held["lockfile_sha256"] = ran["lockfile_sha256"]
    if built["curation"]["commit"]:
        held["curation_commit"] = built["curation"]["commit"]
    return held


def _metadata(schema: pa.Schema, key: str) -> str:
    return str((schema.metadata or {}).get(key.encode(), b"").decode())


def _schema(given: Path | pa.Table, built: pa.Schema) -> pa.Schema:
    """Return a table's release schema: its gated rows' own, or the build's."""
    return given.schema if isinstance(given, pa.Table) else built


def _origins(schema: pa.Schema) -> dict[str, str]:
    return {
        column.name: (column.metadata or {}).get(b"origin", b"riffle").decode()
        for column in schema
    }


def _cells(
    rows: pa.Table, before: Path | None, limits: curation.Quality
) -> tuple[pa.Table, int]:
    """Keep the publishable cells built from consented rows, and count the rest."""
    columns = json.loads(_metadata(rows.schema, "key") or "[]")
    old = {}
    if before is not None:
        old = {
            tuple(row[name] for name in columns): row[CONTRIBUTORS]
            for row in pq.read_table(before).to_pylist()
        }
    kept = [
        row
        for row in rows.to_pylist()
        if limits.publishable(
            row[BASIS],
            row[CONTRIBUTORS],
            row[TOP_SHARE],
            old.get(tuple(row[name] for name in columns)),
        )
    ]
    return pa.Table.from_pylist(kept, schema=rows.schema), rows.num_rows - len(kept)


def _document(value: Any) -> bytes:
    """Write a JSON file of a release in canonical form, ending with a new line."""
    return hashing.canonical(value) + b"\n"


def _newest(rows: pa.Table, column: str) -> pa.Table:
    """Keep each product's rows of its newest day, in their order."""
    pairs = list(
        zip(
            rows.column(PRODUCT).to_pylist(),
            rows.column(column).to_pylist(),
            strict=True,
        )
    )
    newest: dict[str, Any] = {}
    for product, day in pairs:
        newest[product] = max(day, newest.get(product, day))
    return rows.filter(
        pa.array([newest[product] == day for product, day in pairs], pa.bool_())
    )


def _grouped(
    tables: Mapping[str, pa.Table], products: Mapping[str, str]
) -> dict[str, bytes]:
    """Return each item's, set's, list's, and event's rows from every table.

    Each gets one JSON file.

    A row that names a product and no item, such as a game's own printing row, a
    product, or a price, is the item's whose printing the product is, as the build's
    catalog and the tables naming both say. A table in ``NEWEST`` gives each product's
    newest day only.
    """
    printed = dict(products) | {
        row[PRODUCT]: row[ITEM]
        for rows in tables.values()
        if {ITEM, PRODUCT} <= set(rows.column_names)
        for row in rows.select([PRODUCT, ITEM]).to_pylist()
        if row[PRODUCT] is not None
    }
    held: dict[str, dict[str, list[Any]]] = {}
    for name, rows in sorted(tables.items()):
        columns = set(rows.column_names)
        shown = (
            _newest(rows, NEWEST[name])
            if name in NEWEST and PRODUCT in columns
            else rows
        )
        for row in shown.to_pylist():
            keys = {column: row[column] for column in GROUPS if column in columns}
            if ITEM not in columns and PRODUCT in columns:
                keys[ITEM] = printed.get(row[PRODUCT])
            for column, value in keys.items():
                if value is not None:
                    held.setdefault(f"{GROUPS[column]}/{value}.json", {}).setdefault(
                        name, []
                    ).append(hashing.plain(row))
    return {path: _document(found) for path, found in sorted(held.items())}


def _archive(target: Path, table: str, members: Mapping[str, Path]) -> dict[str, Any]:
    """Write one table's archive the same way every time.

    Members are stored, sorted, with fixed times and modes.
    """
    path = target / f"{table}.zip"
    with zipfile.ZipFile(path, "w", zipfile.ZIP_STORED) as archive:
        for name, source in sorted(members.items()):
            entry = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
            entry.external_attr = 0o100644 << 16
            entry.create_system = 3
            archive.writestr(entry, source.read_bytes())
    return {
        "path": path.name,
        "bytes": path.stat().st_size,
        "sha256": hashing.sha256(path),
        "table": table,
        "members": [
            {"path": name, "sha256": hashing.sha256(source)}
            for name, source in sorted(members.items())
        ],
    }


def _listed(folder: Path, leave: Iterable[str]) -> dict[str, Path]:
    skipped = set(leave)
    return {
        path.relative_to(folder).as_posix(): path
        for path in sorted(folder.rglob("*"))
        if path.is_file() and path.relative_to(folder).as_posix() not in skipped
    }


def _archives(manifest: Mapping[str, Any]) -> set[str]:
    return {each["path"] for each in manifest.get("deposit", {}).get("archives", ())}


def bucketed(folder: Path, manifest: Mapping[str, Any]) -> dict[str, Path]:
    """Return a release's files as a bucket holds them, by path.

    That is every one but a deposit's archives.
    """
    return _listed(folder, _archives(manifest))


def _zenodo_metadata(
    manifest: Mapping[str, Any], description: Mapping[str, Any]
) -> dict[str, Any]:
    related = []
    if manifest.get("predecessor_doi"):
        related.append(
            {
                "relation": "isNewVersionOf",
                "identifier": manifest["predecessor_doi"],
                "scheme": "doi",
            }
        )
    if manifest["environment"]["code"].get("doi"):
        related.append(
            {
                "relation": "isCompiledBy",
                "identifier": manifest["environment"]["code"]["doi"],
                "scheme": "doi",
            }
        )
    return {
        "upload_type": "dataset",
        "title": f"{description['title']} {manifest['version']}",
        "creators": [
            {
                "name": (
                    f"{each.get('family-names', '')}, {each.get('given-names', '')}"
                ).strip(", ")
            }
            | ({"orcid": each["orcid"].rsplit("/", 1)[-1]} if each.get("orcid") else {})
            for each in description["creators"]
        ],
        "description": description["summary"],
        "access_right": "open",
        "license": manifest["license"]["spdx"].lower(),
        "version": manifest["version"],
        "keywords": list(description.get("keywords", ())),
        "related_identifiers": related,
    }


def _write(
    plan: _Plan,
    *,
    root: Path | None,
    curated: Path | None,
    zenodo: Zenodo | None,
    clock: Callable[[], datetime],
) -> Staged:
    """Write one release folder from its plan, and move it into place whole."""
    descriptions = curation.datasets(curated)
    if plan.dataset not in descriptions:
        raise Refused(
            f"{plan.dataset} has no description in curation's datasets folder, so it "
            "cannot be described"
        )
    description = descriptions[plan.dataset]
    channels = (
        (PRIVATE_CHANNEL,)
        if plan.channel == PRIVATE_CHANNEL
        else ("deposit",)
        if zenodo
        else PUBLIC_CHANNELS
    )
    held = staged(plan.dataset, channels, root)
    before: tuple[versions.Version | None, Path | None] = (
        held[-1] if held else (None, None)
    )
    home(plan.dataset, plan.channel, root).mkdir(parents=True, exist_ok=True)
    work = home(plan.dataset, plan.channel, root) / f".partial-{os.getpid()}"
    shutil.rmtree(work, ignore_errors=True)
    (work / "schema").mkdir(parents=True)
    try:
        return _filled(plan, work, description, before, root, curated, zenodo, clock)
    except BaseException:
        shutil.rmtree(work, ignore_errors=True)
        raise


@dataclass
class _Tables:
    """A release's written tables: rows, manifest entries, schemas, and descriptions."""

    rows: dict[str, pa.Table] = field(default_factory=dict)
    entries: list[dict[str, Any]] = field(default_factory=list)
    schemas: dict[str, Any] = field(default_factory=dict)
    about: dict[str, str] = field(default_factory=dict)
    consented: dict[str, Any] | None = None
    """What the consented cells' gate kept back, when a table holds such cells."""


def _consented(
    rows: pa.Table,
    prior: Path | None,
    curated: Path | None,
    held: Mapping[str, Any] | None,
) -> tuple[pa.Table, dict[str, Any]]:
    """Keep the publishable consented cells, and add the rest to what was suppressed."""
    limits = curation.quality(curated)
    kept, dropped = _cells(rows, prior, limits)
    return kept, {
        "min_contributors": limits.min_contributors,
        "max_contributor_share": limits.max_share,
        "difference_check": True,
        "suppressed": (held or {}).get("suppressed", 0) + dropped,
    }


def _tables(
    plan: _Plan, work: Path, before: Path | None, curated: Path | None
) -> _Tables:
    """Write each release table with its schema and, when small and flat, a CSV copy."""
    written = _Tables()
    for name, given in sorted(plan.tables.items()):
        target = work / f"{name}.parquet"
        rows = pq.read_table(given) if isinstance(given, Path) else given
        if (
            BASIS in rows.column_names
            and curation.CONSENTED in rows.column(BASIS).to_pylist()
        ):
            prior = (
                before / target.name
                if before and (before / target.name).exists()
                else None
            )
            rows, written.consented = _consented(
                rows, prior, curated, written.consented
            )
            pq.write_table(rows, target, **export.SETTINGS)
        elif isinstance(given, Path):
            shutil.copyfile(given, target)
        else:
            pq.write_table(given, target, **export.SETTINGS)
        written.rows[name] = rows
        written.schemas[name] = contracts.document(rows.schema)
        written.about[name] = _metadata(rows.schema, "description")
        files.write_json(work / "schema" / f"{name}.json", written.schemas[name])
        if rows.num_rows < CSV_ROWS and not any(
            pa.types.is_nested(column.type) for column in rows.schema
        ):
            pcsv.write_csv(rows, work / f"{name}.csv")
        written.entries.append(
            {
                "path": target.name,
                "bytes": target.stat().st_size,
                "sha256": hashing.sha256(target),
                "content_sha256": export.content(rows),
                "rows": rows.num_rows,
                "table": name,
                "schema_version": (
                    f"{_metadata(rows.schema, 'schema_version') or 1}.0.0"
                ),
            }
        )
    return written


def _manifest(
    plan: _Plan,
    written: _Tables,
    difference: Mapping[str, Any],
    version: versions.Version,
    description: Mapping[str, Any],
    previous: Mapping[str, Any],
    created: str,
) -> dict[str, Any]:
    """Return a release's manifest, less its deposit, its other files, and its DOI."""
    manifest: dict[str, Any] = {
        "manifest_version": MANIFEST_VERSION,
        "dataset": plan.dataset,
        "version": str(version),
        "channel": plan.channel,
        "created": created,
        "build_id": plan.build_id,
        "license": {
            "spdx": description["licence"],
            "url": f"https://spdx.org/licenses/{description['licence']}.html",
            "covers": descriptors.COVERS,
        },
        "attributions": plan.attributions,
        "permissions": plan.permissions,
        "inputs": plan.inputs,
        "coverage": plan.coverage,
        "environment": plan.environment,
        "tables": written.entries,
        "schemas": {name: f"schema/{name}.json" for name in written.rows},
        "compatibility": {
            entry["table"]: int(entry["schema_version"].split(".")[0])
            for entry in written.entries
        },
        "diff": {"data": DIFF, "changelog": CHANGES}
        | ({"against": difference["against"]} if difference["against"] else {}),
        "datasheet": "datasheet.md",
        "citation": "CITATION.cff",
        "croissant": "croissant.json",
        "datapackage": "datapackage.json",
        "provenance": {
            "statement": PROVENANCE,
            "predicate_type": descriptors.SLSA,
            "level": descriptors.LEVEL,
        },
        "signatures": {name: bundle_name(name) for name in (NAME, SUMS, PROVENANCE)},
    }
    optional = {
        "predecessor": previous.get("version"),
        "predecessor_doi": previous.get("doi"),
        "built_from": plan.built_from,
        "consented_cells": written.consented,
    }
    return manifest | {key: value for key, value in optional.items() if value}


def _people(named: set[str]) -> str:
    """Return what a README says of the players a release's columns name.

    It is empty when they name none.
    """
    if PERSONAL & named:
        return descriptors.PEOPLE["handles"]
    if descriptors.PERSON in named:
        return descriptors.PEOPLE["pseudonyms"]
    return ""


def _described(
    work: Path,
    manifest: Mapping[str, Any],
    description: Mapping[str, Any],
    written: _Tables,
    lines: list[str],
) -> None:
    """Write the files that describe a release.

    They are its changelog, README, datasheet, and catalogue entries.
    """
    files.atomic_write(work / CHANGES, "# Changelog\n\n" + "\n".join(lines) + "\n")
    people = _people(
        {name for rows in written.rows.values() for name in rows.column_names}
    )
    files.atomic_write(
        work / "README.md",
        descriptors.readme(manifest, description, TRUST[manifest["channel"]], people),
    )
    files.atomic_write(
        work / "datasheet.md",
        descriptors.datasheet(manifest, description, written.about, lines[2:]),
    )
    files.atomic_write(
        work / "CITATION.cff", descriptors.citation(manifest, description)
    )
    files.write_json(
        work / "croissant.json",
        descriptors.croissant(manifest, description, written.schemas),
    )
    files.write_json(
        work / "datapackage.json", descriptors.datapackage(manifest, description)
    )


def _deposit(work: Path, tables: Iterable[str]) -> dict[str, Any]:
    """Write one archive per table for a deposit, and return their manifest entry."""
    return {
        "archives": [
            _archive(
                work,
                name,
                {
                    f"{name}.parquet": work / f"{name}.parquet",
                    f"schema/{name}.json": work / "schema" / f"{name}.json",
                }
                | (
                    {f"{name}.csv": work / f"{name}.csv"}
                    if (work / f"{name}.csv").exists()
                    else {}
                ),
            )
            for name in tables
        ]
    }


def _sealed(
    work: Path, manifest: dict[str, Any], unnamed: int, clock: Callable[[], datetime]
) -> None:
    """Write the provenance, the manifest with all other digests, then SHA256SUMS."""
    subjects = {
        path: hashing.sha256(found) for path, found in bucketed(work, manifest).items()
    }
    statement = descriptors.provenance(
        manifest, subjects, unnamed, times.stamp(clock())
    )
    files.write_json(work / manifest["provenance"]["statement"], statement)
    tables = {entry["path"] for entry in manifest["tables"]}
    manifest["other_files"] = [
        {"path": path, "bytes": found.stat().st_size, "sha256": hashing.sha256(found)}
        for path, found in _listed(work, _archives(manifest) | tables).items()
    ]
    validation.check(manifest, validation.MANIFEST)
    files.write_json(work / NAME, manifest)
    sums = "".join(
        f"{hashing.sha256(found)}  {path}\n"
        for path, found in _listed(work, ()).items()
    )
    files.atomic_write(work / SUMS, sums)


def _filled(
    plan: _Plan,
    work: Path,
    description: Mapping[str, Any],
    before: tuple[versions.Version | None, Path | None],
    root: Path | None,
    curated: Path | None,
    zenodo: Zenodo | None,
    clock: Callable[[], datetime],
) -> Staged:
    written = _tables(plan, work, before[1], curated)
    for path, data in {
        **_grouped(written.rows, plan.products),
        **plan.documents,
    }.items():
        files.atomic_write(work / path, data)
    difference = diff.difference(
        before[1], work, list(written.rows), {"inputs": plan.inputs}, plan.fed
    )
    version = versions.chosen(
        plan.day,
        before[0],
        _taken(plan.dataset, plan.channel, root),
        diff.breaking(difference),
    )
    previous = files.read_json(before[1] / NAME) if before[1] else {}
    manifest = _manifest(
        plan, written, difference, version, description, previous, times.stamp(clock())
    )
    draft = None
    if zenodo is not None:
        record = (
            (files.read_json(before[1].parent / f"{before[1].name}{DEPOSIT}") or {})
            if before[1]
            else {}
        )
        draft = zenodo.reserve(
            _zenodo_metadata(manifest, description), record.get("draft")
        )
        manifest |= {"channel": "deposit", "doi": draft.doi}
    lines = diff.changelog(difference, plan.dataset, str(version))
    files.write_json(work / DIFF, difference)
    _described(work, manifest, description, written, lines)
    if zenodo is not None:
        manifest["deposit"] = _deposit(work, written.rows)
    refuse(work, root=root)
    _sealed(work, manifest, plan.unnamed, clock)

    final = home(plan.dataset, plan.channel, root) / str(version)
    work.rename(final)
    if draft is not None:
        files.write_json(
            final.parent / f"{version}{DEPOSIT}",
            {"draft": draft.id, "doi": draft.doi, "published": False},
        )
    return Staged(plan.dataset, str(version), manifest["channel"], final)


def _attributions(
    register: Mapping[str, Any],
    dataset: str,
    sources: Iterable[str],
    origins: Mapping[str, Mapping[str, str]],
) -> list[dict[str, Any]]:
    found = []
    for source in sorted(sources):
        held = rights.row(register, source, dataset)
        entry = {
            "source": source,
            "text": held.get("attribution") or f"Data from {source}.",
            "columns": sorted(
                f"{table}.{column}"
                for table, columns in origins.items()
                for column, origin in columns.items()
                if source in origin.split(",")
            ),
            "used_under": held.get("used_under")
            or "its terms, as the register records them",
        }
        if held.get("attribution_url"):
            entry["url"] = held["attribution_url"]
        if held.get("notices"):
            entry["notices"] = list(held["notices"])
        found.append(entry)
    return found


def _products(
    which: str, built: Mapping[str, Any], root: Path | None
) -> dict[str, str]:
    """Return the item each product is a printing of.

    It comes from the build's own catalog, or the one served now.
    """
    own = any(
        each["dataset"] == CATALOG and each["table"] == PRINTINGS
        for each in built["tables"]
    )
    try:
        path = build.where(
            which if own else build.CURRENT, CATALOG, PRINTINGS, root=root
        )
    except Unreadable:
        return {}
    rows = pq.read_table(path, columns=[PRODUCT, ITEM]).to_pylist()
    return {row[PRODUCT]: row[ITEM] for row in rows if row[ITEM] is not None}


def stage(
    build_id: str,
    dataset: str,
    *,
    attempts: Callable[[str], Iterable[Any]],
    deposit: Zenodo | None = None,
    root: Path | None = None,
    curated: Path | None = None,
    register: Mapping[str, Mapping[str, Any]] | None = None,
    clock: Callable[[], datetime] = times.now,
) -> Staging:
    """Stage a dataset of a build as a release, and its private half when it has one.

    Args:
        build_id: The build, or ``current`` for the build the dataset is read from now.
        dataset: The dataset.
        attempts: The attempt log of a source, by the source's name, for the coverage.
        deposit: Zenodo, to stage a deposit: its draft is made and its DOI reserved
            first.
        root: The data directory; the one in use when not given.
        curated: The curation folder; the checkout's own when not given.
        register: The rights register; the private one in the data directory when not
            given.
        clock: The time the release is stamped with.

    Raises:
        Refused: The dataset is never released, has nothing the gate lets through, or
            cannot be described.
    """
    if dataset == build.PRIVATE:
        raise Refused(f"the {build.PRIVATE} dataset is never released")
    private = dataset in PRIVATE_DATASETS
    held_in = build.PRIVATE if private else dataset
    which = build.current(held_in, root=root) if build_id == build.CURRENT else build_id
    if which is None:
        raise Refused(f"no build holds {dataset}")
    built = build.manifest(which, root=root)
    names = [
        each["table"]
        for each in built["tables"]
        if each["dataset"] == held_in
        and (not private or each["table"] in PRIVATE_DATASETS[dataset])
    ]
    if not names:
        raise Refused(f"build {which} holds no table of {dataset}")
    held = files.layout(root).builds / which
    dbt = files.read_json(held / "dbt" / "manifest.json")
    sources = sorted({each["source"] for each in built["inputs"]})
    fed = {
        table: found & set(sources)
        for table, found in rights.lineage(dbt, held_in, names, sources).items()
    }
    register = (
        curation.register(files.layout(root).private_curation)
        if register is None
        else register
    )
    schemas = {
        name: pq.read_schema(build.where(which, held_in, name, root=root))
        for name in names
    }
    personal = {
        name: sorted(PERSONAL & set(schema.names)) for name, schema in schemas.items()
    }
    refused = {
        name: f"it names a person ({', '.join(found)})"
        for name, found in personal.items()
        if found and not private
    }
    followed = rowgate.follows(
        {name: held for name, held in schemas.items() if name not in refused}
    )
    gate = rights.judge(
        register,
        dataset,
        {
            name: fed[name]
            for name in names
            if name not in refused and name not in followed
        },
    )
    split = rowgate.gate(
        {
            name: pq.read_table(build.where(which, held_in, name, root=root))
            for name in followed
        },
        followed,
        fed,
        lambda source: rights.permission(register, source, dataset),
    )
    blocked_by = {**gate.refused, **split.refused}
    refused |= {
        table: f"{', '.join(blocked)} {'does' if len(blocked) == 1 else 'do'} not let "
        + ("its rows" if table in followed else "it")
        + " be released"
        for table, blocked in blocked_by.items()
    }
    excluded = [
        {
            "source": source,
            "feeds": sorted(
                {each["feed"] for each in built["inputs"] if each["source"] == source}
            ),
            "tables": sorted(
                table for table, blocked in blocked_by.items() if source in blocked
            ),
        }
        for source in sorted(set().union(*blocked_by.values()))
    ]
    env = environment(built)
    created = built["created"]
    products = _products(which, built, root)
    channels = (
        ((PRIVATE_CHANNEL, (rights.SHOW, rights.RELEASE), gate.shown + gate.released),)
        if private
        else (
            (PRIVATE_CHANNEL, (rights.SHOW,), gate.shown),
            ("latest", (rights.RELEASE,), gate.released),
        )
    )
    made = []
    for channel, allowed, whole in channels:
        given = {
            name: (build.where(which, held_in, name, root=root), fed[name])
            for name in whole
        }
        for each in allowed:
            given |= split.channels[each]
        texted = texts.gated(
            {name: held for name, (held, _fed) in given.items()},
            lambda source: texts.allowed(register, source, dataset),
        )
        given |= {name: (rows, given[name][1]) for name, rows in texted.items()}
        if given:
            chosen = sorted(given)
            carried = set().union(*(given[name][1] for name in chosen))
            used = [each for each in built["inputs"] if each["source"] in carried]
            logged = [
                attempt for source in sorted(carried) for attempt in attempts(source)
            ]
            public = [
                source
                for source in carried
                if rights.row(register, source, dataset).get("public") == "yes"
            ]
            plan = _Plan(
                dataset=dataset,
                channel=channel,
                build_id=which,
                created=created,
                day=date.fromisoformat(which[:8]),
                environment=env,
                tables={name: given[name][0] for name in chosen},
                fed={name: given[name][1] for name in chosen},
                inputs=coverage.inputs(used, logged, public),
                coverage={
                    "feeds": coverage.feeds(used, logged, times.parse(created).date()),
                    "excluded": excluded,
                },
                permissions=[
                    {
                        "source": source,
                        "permission": rights.permission(register, source, dataset),
                    }
                    | (
                        {"register_row": row}
                        if (row := rights.row(register, source, dataset).get("id"))
                        else {}
                    )
                    for source in sorted(carried)
                ],
                attributions=_attributions(
                    register,
                    dataset,
                    carried,
                    {
                        name: _origins(_schema(given[name][0], schemas[name]))
                        for name in chosen
                    },
                ),
                unnamed=len(built["inputs"]) - len(used),
                products=products,
            )
            made.append(
                _write(
                    plan,
                    root=root,
                    curated=curated,
                    zenodo=deposit if channel != PRIVATE_CHANNEL else None,
                    clock=clock,
                )
            )
    if not made:
        raise Refused(
            f"nothing of {dataset} may be released: "
            + "; ".join(f"{table}: {why}" for table, why in sorted(refused.items()))
            + (
                ""
                if register
                else ". There is no register, so every source lacks a row"
            )
        )
    return Staging(
        tuple(made),
        refused,
        tuple(sorted(gate.left_out + split.left_out)),
        bool(register),
    )


def external(
    path: Path,
    *,
    root: Path | None = None,
    curated: Path | None = None,
    clock: Callable[[], datetime] = times.now,
) -> Staged:
    """Stage a release made outside the platform's build, like the engine's behaviours.

    The folder holds ``manifest.json`` (the dataset, its ``build_id`` and ``created``
    time, its ``environment`` as a release names it, ``built_from``, the releases it was
    made from, each by dataset, version, and optionally its manifest's digest,
    ``games``, each game's item ids (or the older single ``game``), and ``parsed``, each
    parsed item's parser version and the lines it left unread) and one JSON document per
    item, each naming its ``item_id``. The documents become one table and one file per
    item under a folder named for the dataset; coverage is kept per game.

    Raises:
        Refused: The folder names a release that is not staged here, or one whose
            manifest differs from the digest it names.
    """
    held = files.read_json(path / NAME)
    if (
        not isinstance(held, dict)
        or not {"dataset", "build_id", "created", "environment", "built_from"}
        <= held.keys()
    ):
        raise Refused(
            f"{path / NAME} does not say its dataset, build, time, environment, and "
            "what it was built from"
        )
    dataset = held["dataset"]
    pairs = (
        held["built_from"]
        if isinstance(held["built_from"], list)
        else [held["built_from"]]
    )
    for pair in pairs:
        found = [
            folder
            for version, folder in staged(
                pair["dataset"], (*PUBLIC_CHANNELS, PRIVATE_CHANNEL), root
            )
            if str(version) == pair["version"]
        ]
        if not found:
            raise Refused(
                f"{dataset} was built from {pair['dataset']} {pair['version']}, which "
                "is not a release here"
            )
        if pair.get("manifest_sha256") and pair["manifest_sha256"] != hashing.sha256(
            found[0] / NAME
        ):
            raise Refused(
                f"{pair['dataset']} {pair['version']} is not the release {dataset} was "
                "built from"
            )
    documents = {
        document["item_id"]: document
        for document in (
            files.read_json(each)
            for each in sorted(path.glob("*.json"))
            if each.name != NAME
        )
    }
    parsed = held.get("parsed", {})
    games = held.get("games") or {held.get("game", "all"): list(documents)}
    rows = [
        {
            "item_id": item_id,
            "face": document.get("face", 0),
            "language_version": document.get("language_version"),
            "source": document.get("source"),
            "status": document.get("status"),
            "carried": document.get("carried", False),
            "parser_version": parsed.get(item_id, {}).get("parser_version"),
            "unread": list(parsed.get(item_id, {}).get("unread", ())),
            "tests": list(document.get("tests", ())),
            "behaviour": hashing.canonical(document).decode(),
        }
        for item_id, document in documents.items()
    ]
    table = pa.Table.from_pylist(
        sorted(rows, key=lambda row: row["item_id"]),
        schema=_EXTERNAL.with_metadata(
            {
                "dataset": dataset,
                "table": dataset,
                "key": '["item_id"]',
                "schema_version": "1",
                "description": (
                    "One item's behaviour, as the engine's language writes it."
                ),
            }
        ),
    )
    plan = _Plan(
        dataset=dataset,
        channel="latest",
        build_id=held["build_id"],
        created=held["created"],
        day=times.parse(held["created"]).date(),
        environment=held["environment"],
        tables={dataset: table},
        fed={dataset: frozenset()},
        coverage={
            "feeds": [],
            "excluded": [],
            "behaviours": {
                game: _ladder([documents[key] for key in keys])
                for game, keys in games.items()
            },
        },
        built_from=[
            {"dataset": pair["dataset"], "version": pair["version"]}
            | (
                {"manifest_sha256": pair["manifest_sha256"]}
                if pair.get("manifest_sha256")
                else {}
            )
            for pair in pairs
        ],
        documents={
            f"{dataset}/{document['item_id']}.json": _document(document)
            for document in documents.values()
        },
    )
    return _write(plan, root=root, curated=curated, zenodo=None, clock=clock)


_EXTERNAL = pa.schema(
    [
        pa.field("item_id", pa.string(), nullable=False, metadata={"origin": "riffle"}),
        pa.field("face", pa.int16(), nullable=False, metadata={"origin": "riffle"}),
        pa.field("language_version", pa.string(), metadata={"origin": "riffle"}),
        pa.field("source", pa.string(), metadata={"origin": "riffle"}),
        pa.field("status", pa.string(), metadata={"origin": "riffle"}),
        pa.field("carried", pa.bool_(), nullable=False, metadata={"origin": "riffle"}),
        pa.field(
            "parser_version",
            pa.string(),
            metadata={
                "origin": "riffle",
                "description": "The parser that wrote it; none when written by hand.",
            },
        ),
        pa.field(
            "unread",
            pa.list_(pa.string()),
            metadata={
                "origin": "riffle",
                "description": "The lines of its text the parser did not read.",
            },
        ),
        pa.field("tests", pa.list_(pa.string()), metadata={"origin": "riffle"}),
        pa.field(
            "behaviour",
            pa.string(),
            metadata={
                "origin": "riffle",
                "description": "The item's whole document, as canonical JSON.",
            },
        ),
    ]
)
LADDER = ("parsed", "executes", "tested")
"""The statuses a behaviour climbs, lowest first; one written by hand starts on the
first rung, and one the parser could not wholly read (source ``needs_engine_change``) is
on none."""


def _ladder(documents: Sequence[Mapping[str, Any]]) -> dict[str, float]:
    """Return the share of the documents at or above each rung of the ladder."""
    rungs = [
        -1
        if each.get("source") == "needs_engine_change"
        else LADDER.index(
            "parsed"
            if each.get("status") == "written"
            else each.get("status", "parsed")
        )
        for each in documents
    ]
    return {
        f"items_{name}": sum(rung >= place for rung in rungs) / max(len(rungs), 1)
        for place, name in enumerate(LADDER)
    }


def discard(staged_release: Staged) -> None:
    """Set a staged release aside so it is never published; its version stays taken."""
    target = staged_release.path.with_name(staged_release.path.name + DISCARDED)
    if not staged_release.path.is_dir():
        raise Unreadable(staged_release.path, "is not a staged release")
    shutil.rmtree(target, ignore_errors=True)
    staged_release.path.rename(target)
