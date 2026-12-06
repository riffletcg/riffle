"""Staging a release: one dataset of one build, gated, described, and checksummed in a folder.

A staged release is a folder under the data directory's ``releases``, the public channels'
at ``<dataset>/<version>/`` and the private channel's at ``private/<dataset>/<version>/``,
written whole under a temporary name and renamed into place. It holds:

    <table>.parquet, schema/<table>.json   each table as the build wrote it, and its Arrow schema
    <table>.csv                            beside a flat table of fewer than 100,000 rows
    items/, sets/, lists/, events/         each item's, set's, list's, and event's rows, for the edge
    manifest.json, SHA256SUMS              what the release is, and the digest of every other file
    README.md, datasheet.md, CITATION.cff, croissant.json, datapackage.json, provenance.intoto.json
    diff.json, CHANGELOG.md                the difference from the version before, in the channel
    <table>.zip                            for a deposit, one deterministic archive per table

The rights gate splits the dataset's tables between the public channel, the private channel,
nothing named (a source kept internal), and refused. A table that names a person (a handle,
a user id, an address) is refused too. A table holding rows built from data people chose to
share (``basis = consented``) keeps only the cells drawn from enough contributors, none
holding too large a share, whose change since the version before comes from enough of them.

The version is chosen by the compatibility rules from the difference. For a deposit, the
draft and its DOI are reserved at Zenodo before anything is checksummed, so every file that
names the DOI is covered by the checksums and later by the signatures.
"""

import json
import os
import re
import shutil
import zipfile
from collections.abc import Callable, Iterable, Mapping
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
from riffle.releases import coverage, descriptors, diff, rights, rowgate, validation, versions
from riffle.releases.signing import TRUST, bundle_name
from riffle.releases.zenodo import Zenodo

NAME = "manifest.json"
SUMS = "SHA256SUMS"
DIFF = "diff.json"
CHANGES = "CHANGELOG.md"
DEPOSIT = ".deposit.json"
MANIFEST_VERSION = "2.0.0"
CSV_ROWS = 100_000
GROUPS = {"item_id": "items", "set_id": "sets", "list_id": "lists", "event_id": "events"}
ITEM, PRODUCT = "item_id", "product_id"
PERSONAL = frozenset({"handle", "user_id", "email"})
BASIS, CONTRIBUTORS, TOP_SHARE = "basis", "contributors", "top_share"
PUBLIC_CHANNELS = ("latest", "deposit")
PRIVATE_CHANNEL = "private"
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
    """Whether a register was read; without one, everything needing a permission is refused."""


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
    coverage: dict[str, Any] = field(default_factory=lambda: {"feeds": [], "excluded": []})
    permissions: list[dict[str, Any]] = field(default_factory=list)
    attributions: list[dict[str, Any]] = field(default_factory=list)
    built_from: list[dict[str, Any]] = field(default_factory=list)
    documents: dict[str, bytes] = field(default_factory=dict)
    unnamed: int = 0
    """How many of the build's inputs the release does not name."""


def home(dataset: str, channel: str, root: Path | None = None) -> Path:
    """Return the folder a dataset's releases in a channel are staged in."""
    base = files.layout(root).releases
    return base / PRIVATE_CHANNEL / dataset if channel == PRIVATE_CHANNEL else base / dataset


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
    names = (path.name.removesuffix(DISCARDED) for path in folder.iterdir()) if folder.is_dir() else ()
    return [versions.parse(name) for name in names if versions.FORM.fullmatch(name)]


def _public(address: str | None) -> str:
    """Return a repository's address as a reader opens it: https, without .git."""
    held = re.sub(r"^ssh://(?:[^@/]+@)?([^/:]+)(?::\d+)?/", r"https://\1/", address or "")
    return held.removesuffix(".git")


def environment(built: Mapping[str, Any]) -> dict[str, Any]:
    """Return a release's environment from its build's manifest.

    Raises:
        Refused: The build ran outside a container image or a checkout, or its code is at no tag.
    """
    ran, code = built["environment"], built["code"]
    if not ran["image"]:
        raise Refused(f"build {built['build_id']} ran outside a container image; a release names its image")
    if not code["commit"]:
        raise Refused(f"build {built['build_id']} ran outside a checkout; a release names its commit")
    if not code["tag"]:
        raise Refused(f"no tag points at the build's commit {code['commit']}; a release names its tag")
    held = {
        "image": ran["image"],
        "threads": ran["threads"],
        "platform": dict(ran["platform"]),
        "engines": dict(built["engine"]),
        "parquet": dict(built["parquet"]),
        "code": {"repository": _public(code["repository"]), "tag": code["tag"], "commit": code["commit"]},
    }
    if ran["lockfile_sha256"]:
        held["lockfile_sha256"] = ran["lockfile_sha256"]
    if built["curation"]["commit"]:
        held["curation_commit"] = built["curation"]["commit"]
    return held


def _metadata(schema: pa.Schema, key: str) -> str:
    return (schema.metadata or {}).get(key.encode(), b"").decode()


def _schema(given: Path | pa.Table, built: pa.Schema) -> pa.Schema:
    """Return the schema a table is released with: its gated rows' own, or the build's."""
    return given.schema if isinstance(given, pa.Table) else built


def _origins(schema: pa.Schema) -> dict[str, str]:
    return {column.name: (column.metadata or {}).get(b"origin", b"riffle").decode() for column in schema}


def _cells(rows: pa.Table, before: Path | None, limits: curation.Quality) -> tuple[pa.Table, int]:
    """Keep the cells built from consented rows that may be published, and count the rest."""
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
            row[BASIS], row[CONTRIBUTORS], row[TOP_SHARE], old.get(tuple(row[name] for name in columns))
        )
    ]
    return pa.Table.from_pylist(kept, schema=rows.schema), rows.num_rows - len(kept)


def _document(value: Any) -> bytes:
    """Write a JSON file of a release in canonical form, ending with a new line."""
    return hashing.canonical(value) + b"\n"


def _grouped(tables: Mapping[str, pa.Table]) -> dict[str, bytes]:
    """Return each item's, set's, list's, and event's rows from every table, one JSON file each.

    A row that names a product and no item, such as a game's own printing row or a product,
    is the item's whose printing the product is, as the tables naming both say.
    """
    printed = {
        row[PRODUCT]: row[ITEM]
        for rows in tables.values()
        if {ITEM, PRODUCT} <= set(rows.column_names)
        for row in rows.select([PRODUCT, ITEM]).to_pylist()
        if row[PRODUCT] is not None
    }
    held: dict[str, dict[str, list[Any]]] = {}
    for name, rows in sorted(tables.items()):
        columns = set(rows.column_names)
        for row in rows.to_pylist():
            keys = {column: row[column] for column in GROUPS if column in columns}
            if ITEM not in columns and PRODUCT in columns:
                keys[ITEM] = printed.get(row[PRODUCT])
            for column, value in keys.items():
                if value is not None:
                    held.setdefault(f"{GROUPS[column]}/{value}.json", {}).setdefault(name, []).append(
                        hashing.plain(row)
                    )
    return {path: _document(found) for path, found in sorted(held.items())}


def _archive(target: Path, table: str, members: Mapping[str, Path]) -> dict[str, Any]:
    """Write one table's archive the same way every time: stored, sorted, with fixed times and modes."""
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
            {"path": name, "sha256": hashing.sha256(source)} for name, source in sorted(members.items())
        ],
    }


def _listed(folder: Path, leave: Iterable[str]) -> dict[str, Path]:
    skipped = set(leave)
    return {
        path.relative_to(folder).as_posix(): path
        for path in sorted(folder.rglob("*"))
        if path.is_file() and path.relative_to(folder).as_posix() not in skipped
    }


def _zenodo_metadata(manifest: Mapping[str, Any], description: Mapping[str, Any]) -> dict[str, Any]:
    related = []
    if manifest.get("predecessor_doi"):
        related.append(
            {"relation": "isNewVersionOf", "identifier": manifest["predecessor_doi"], "scheme": "doi"}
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
            {"name": f"{each.get('family-names', '')}, {each.get('given-names', '')}".strip(", ")}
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
            f"{plan.dataset} has no description in curation's datasets folder, so it cannot be described"
        )
    description = descriptions[plan.dataset]
    channels = (
        (PRIVATE_CHANNEL,) if plan.channel == PRIVATE_CHANNEL else ("deposit",) if zenodo else PUBLIC_CHANNELS
    )
    held = staged(plan.dataset, channels, root)
    before: tuple[versions.Version | None, Path | None] = held[-1] if held else (None, None)
    home(plan.dataset, plan.channel, root).mkdir(parents=True, exist_ok=True)
    work = home(plan.dataset, plan.channel, root) / f".partial-{os.getpid()}"
    shutil.rmtree(work, ignore_errors=True)
    (work / "schema").mkdir(parents=True)
    try:
        return _filled(plan, work, description, before, root, curated, zenodo, clock)
    except BaseException:
        shutil.rmtree(work, ignore_errors=True)
        raise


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
    tables, entries, schemas, about = {}, [], {}, {}
    consented: dict[str, Any] | None = None
    for name, given in sorted(plan.tables.items()):
        target = work / f"{name}.parquet"
        rows = pq.read_table(given) if isinstance(given, Path) else given
        if BASIS in rows.column_names and curation.CONSENTED in rows.column(BASIS).to_pylist():
            limits = curation.quality(curated)
            prior = (
                before[1] / f"{name}.parquet"
                if before[1] and (before[1] / f"{name}.parquet").exists()
                else None
            )
            rows, dropped = _cells(rows, prior, limits)
            consented = {
                "min_contributors": limits.min_contributors,
                "max_contributor_share": limits.max_share,
                "difference_check": True,
                "suppressed": (consented or {}).get("suppressed", 0) + dropped,
            }
            given = rows
        if isinstance(given, Path):
            shutil.copyfile(given, target)
        else:
            pq.write_table(given, target, **export.SETTINGS)
        tables[name] = rows
        schemas[name] = contracts.document(rows.schema)
        about[name] = _metadata(rows.schema, "description")
        files.write_json(work / "schema" / f"{name}.json", schemas[name])
        if rows.num_rows < CSV_ROWS and not any(pa.types.is_nested(column.type) for column in rows.schema):
            pcsv.write_csv(rows, work / f"{name}.csv")
        entries.append(
            {
                "path": target.name,
                "bytes": target.stat().st_size,
                "sha256": hashing.sha256(target),
                "content_sha256": export.content(rows),
                "rows": rows.num_rows,
                "table": name,
                "schema_version": f"{_metadata(rows.schema, 'schema_version') or 1}.0.0",
            }
        )
    for path, data in {**_grouped(tables), **plan.documents}.items():
        files.atomic_write(work / path, data)

    difference = diff.difference(before[1], work, list(tables), {"inputs": plan.inputs}, plan.fed)
    version = versions.chosen(
        plan.day, before[0], _taken(plan.dataset, plan.channel, root), diff.breaking(difference)
    )
    previous = files.read_json(before[1] / NAME) if before[1] else {}
    manifest: dict[str, Any] = {
        "manifest_version": MANIFEST_VERSION,
        "dataset": plan.dataset,
        "version": str(version),
        "channel": "deposit" if zenodo else plan.channel,
        "created": times.stamp(clock()),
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
        "tables": entries,
        "schemas": {name: f"schema/{name}.json" for name in tables},
        "compatibility": {
            name: int(entry["schema_version"].split(".")[0])
            for name, entry in zip(tables, entries, strict=True)
        },
        "diff": {"data": DIFF, "changelog": CHANGES}
        | ({"against": difference["against"]} if difference["against"] else {}),
        "datasheet": "datasheet.md",
        "citation": "CITATION.cff",
        "croissant": "croissant.json",
        "datapackage": "datapackage.json",
        "provenance": {
            "statement": "provenance.intoto.json",
            "predicate_type": descriptors.SLSA,
            "level": descriptors.LEVEL,
        },
        "signatures": {NAME: bundle_name(NAME), SUMS: bundle_name(SUMS)},
    }
    if previous:
        manifest["predecessor"] = previous["version"]
    if previous.get("doi"):
        manifest["predecessor_doi"] = previous["doi"]
    if plan.built_from:
        manifest["built_from"] = plan.built_from
    if consented:
        manifest["consented_cells"] = consented
    held_draft = None
    if zenodo is not None:
        record = (
            (files.read_json(before[1].parent / f"{before[1].name}{DEPOSIT}") or {}).get("draft")
            if before[1]
            else None
        )
        held_draft = zenodo.reserve(_zenodo_metadata(manifest, description), record)
        manifest["doi"] = held_draft.doi

    lines = diff.changelog(difference, plan.dataset, str(version))
    files.write_json(work / DIFF, difference)
    files.atomic_write(work / CHANGES, "# Changelog\n\n" + "\n".join(lines) + "\n")
    people = any(descriptors.PERSON in rows.column_names for rows in tables.values())
    files.atomic_write(
        work / "README.md", descriptors.readme(manifest, description, TRUST[manifest["channel"]], people)
    )
    files.atomic_write(work / "datasheet.md", descriptors.datasheet(manifest, description, about, lines[2:]))
    files.atomic_write(work / "CITATION.cff", descriptors.citation(manifest, description))
    files.write_json(work / "croissant.json", descriptors.croissant(manifest, description, schemas))
    files.write_json(work / "datapackage.json", descriptors.datapackage(manifest, description))
    if zenodo is not None:
        manifest["deposit"] = {
            "archives": [
                _archive(
                    work,
                    name,
                    {
                        f"{name}.parquet": work / f"{name}.parquet",
                        f"schema/{name}.json": work / "schema" / f"{name}.json",
                    }
                    | ({f"{name}.csv": work / f"{name}.csv"} if (work / f"{name}.csv").exists() else {}),
                )
                for name in tables
            ]
        }
    archives = {each["path"] for each in manifest.get("deposit", {}).get("archives", ())}
    subjects = {path: hashing.sha256(found) for path, found in _listed(work, archives).items()}
    statement = descriptors.provenance(manifest, subjects, plan.unnamed, times.stamp(clock()))
    files.write_json(work / manifest["provenance"]["statement"], statement)
    tables_paths = {entry["path"] for entry in entries}
    manifest["other_files"] = [
        {"path": path, "bytes": found.stat().st_size, "sha256": hashing.sha256(found)}
        for path, found in _listed(work, archives | tables_paths).items()
    ]
    validation.check(manifest, validation.MANIFEST)
    files.write_json(work / NAME, manifest)
    sums = "".join(f"{hashing.sha256(found)}  {path}\n" for path, found in _listed(work, ()).items())
    files.atomic_write(work / SUMS, sums)

    final = home(plan.dataset, plan.channel, root) / str(version)
    work.rename(final)
    if held_draft is not None:
        files.write_json(
            final.parent / f"{version}{DEPOSIT}",
            {"draft": held_draft.id, "doi": held_draft.doi, "published": False},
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
            "used_under": held.get("used_under") or "its terms, as the register records them",
        }
        if held.get("attribution_url"):
            entry["url"] = held["attribution_url"]
        if held.get("notices"):
            entry["notices"] = list(held["notices"])
        found.append(entry)
    return found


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
        deposit: Zenodo, to stage a deposit: its draft is made and its DOI reserved first.
        root: The data directory; the one in use when not given.
        curated: The curation folder; the checkout's own when not given.
        register: The rights register; the private one in the data directory when not given.
        clock: The time the release is stamped with.

    Raises:
        Refused: The dataset is never released, has nothing the gate lets through, or
            cannot be described.
    """
    if dataset == build.PRIVATE:
        raise Refused(f"the {build.PRIVATE} dataset is never released")
    which = build.current(dataset, root=root) if build_id == build.CURRENT else build_id
    if which is None:
        raise Refused(f"no build holds {dataset}")
    built = build.manifest(which, root=root)
    names = [each["table"] for each in built["tables"] if each["dataset"] == dataset]
    if not names:
        raise Refused(f"build {which} holds no table of {dataset}")
    held = files.layout(root).builds / which
    dbt = files.read_json(held / "dbt" / "manifest.json")
    sources = sorted({each["source"] for each in built["inputs"]})
    fed = {
        table: found & set(sources) for table, found in rights.lineage(dbt, dataset, names, sources).items()
    }
    register = curation.register(files.layout(root).private_curation) if register is None else register
    schemas = {name: pq.read_schema(build.where(which, dataset, name, root=root)) for name in names}
    personal = {name: sorted(PERSONAL & set(schema.names)) for name, schema in schemas.items()}
    refused = {name: f"it names a person ({', '.join(found)})" for name, found in personal.items() if found}
    followed = rowgate.follows({name: held for name, held in schemas.items() if name not in refused})
    gate = rights.judge(
        register, dataset, {name: fed[name] for name in names if name not in refused and name not in followed}
    )
    split = rowgate.gate(
        {name: pq.read_table(build.where(which, dataset, name, root=root)) for name in followed},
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
            "feeds": sorted({each["feed"] for each in built["inputs"] if each["source"] == source}),
            "tables": sorted(table for table, blocked in blocked_by.items() if source in blocked),
        }
        for source in sorted(set().union(*blocked_by.values()))
    ]
    env = environment(built)
    created = built["created"]
    made = []
    for channel, allowed, whole in (
        (PRIVATE_CHANNEL, rights.SHOW, gate.shown),
        ("latest", rights.RELEASE, gate.released),
    ):
        given = {name: (build.where(which, dataset, name, root=root), fed[name]) for name in whole}
        given |= split.channels[allowed]
        if given:
            chosen = sorted(given)
            carried = set().union(*(given[name][1] for name in chosen))
            used = [each for each in built["inputs"] if each["source"] in carried]
            logged = [attempt for source in sorted(carried) for attempt in attempts(source)]
            public = [
                source for source in carried if rights.row(register, source, dataset).get("public") == "yes"
            ]
            plan = _Plan(
                dataset=dataset,
                channel=channel,
                build_id=which,
                created=created,
                day=datetime.strptime(which[:8], "%Y%m%d").date(),
                environment=env,
                tables={name: given[name][0] for name in chosen},
                fed={name: given[name][1] for name in chosen},
                inputs=coverage.inputs(used, logged, public),
                coverage={
                    "feeds": coverage.feeds(used, logged, times.parse(created).date()),
                    "excluded": excluded,
                },
                permissions=[
                    {"source": source, "permission": rights.permission(register, source, dataset)}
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
                    {name: _origins(_schema(given[name][0], schemas[name])) for name in chosen},
                ),
                unnamed=len(built["inputs"]) - len(used),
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
            + ("" if register else ". There is no register, so every source lacks a row")
        )
    return Staging(tuple(made), refused, tuple(sorted(gate.left_out + split.left_out)), bool(register))


def _until(created: str, used: Iterable[Mapping[str, Any]]) -> date:
    """Return the last day of a release's period: the build's, or its last capture's if later."""
    return max([times.parse(created).date(), *(times.parse(each["stamp"]).date() for each in used)])


def external(
    path: Path,
    *,
    root: Path | None = None,
    curated: Path | None = None,
    clock: Callable[[], datetime] = times.now,
) -> Staged:
    """Stage a release made outside the platform's build, such as the engine's behaviours.

    The folder holds ``manifest.json`` (the dataset, its ``build_id`` and ``created`` time, its
    ``environment`` as a release names it, an optional ``game``, and ``built_from``, the
    releases it was made from, each by dataset, version, and optionally its manifest's
    digest) and one JSON document per item, each naming its ``item_id``. The documents become
    one table and one file per item under a folder named for the dataset.

    Raises:
        Refused: The folder names a release that is not staged here, or one whose manifest
            differs from the digest it names.
    """
    held = files.read_json(path / NAME)
    if (
        not isinstance(held, dict)
        or not {"dataset", "build_id", "created", "environment", "built_from"} <= held.keys()
    ):
        raise Refused(
            f"{path / NAME} does not say its dataset, build, time, environment, and what it was built from"
        )
    dataset = held["dataset"]
    pairs = held["built_from"] if isinstance(held["built_from"], list) else [held["built_from"]]
    for pair in pairs:
        found = [
            folder
            for version, folder in staged(pair["dataset"], (*PUBLIC_CHANNELS, PRIVATE_CHANNEL), root)
            if str(version) == pair["version"]
        ]
        if not found:
            raise Refused(
                f"{dataset} was built from {pair['dataset']} {pair['version']}, which is not a release here"
            )
        if pair.get("manifest_sha256") and pair["manifest_sha256"] != hashing.sha256(found[0] / NAME):
            raise Refused(f"{pair['dataset']} {pair['version']} is not the release {dataset} was built from")
    documents = {
        each.stem: files.read_json(each) for each in sorted(path.glob("*.json")) if each.name != NAME
    }
    rows = [
        {
            "item_id": document["item_id"],
            "language_version": document.get("language_version"),
            "source": document.get("source"),
            "status": document.get("status"),
            "tests": list(document.get("tests", ())),
            "behaviour": hashing.canonical(document).decode(),
        }
        for document in documents.values()
    ]
    table = pa.Table.from_pylist(
        sorted(rows, key=lambda row: row["item_id"]),
        schema=_EXTERNAL.with_metadata(
            {
                "dataset": dataset,
                "table": dataset,
                "key": '["item_id"]',
                "schema_version": "1",
                "description": "One item's behaviour, as the engine's language writes it.",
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
            "behaviours": _ladder(documents.values(), held.get("game", "all")),
        },
        built_from=[
            {"dataset": pair["dataset"], "version": pair["version"]}
            | ({"manifest_sha256": pair["manifest_sha256"]} if pair.get("manifest_sha256") else {})
            for pair in pairs
        ],
        documents={
            f"{dataset}/{document['item_id']}.json": _document(document) for document in documents.values()
        },
    )
    return _write(plan, root=root, curated=curated, zenodo=None, clock=clock)


_EXTERNAL = pa.schema(
    [
        pa.field("item_id", pa.string(), nullable=False, metadata={"origin": "riffle"}),
        pa.field("language_version", pa.string(), metadata={"origin": "riffle"}),
        pa.field("source", pa.string(), metadata={"origin": "riffle"}),
        pa.field("status", pa.string(), metadata={"origin": "riffle"}),
        pa.field("tests", pa.list_(pa.string()), metadata={"origin": "riffle"}),
        pa.field(
            "behaviour",
            pa.string(),
            metadata={"origin": "riffle", "description": "The item's whole document, as canonical JSON."},
        ),
    ]
)
LADDER = ("parsed", "executes", "tested")
"""The statuses a behaviour climbs, lowest first; one written by hand starts on the first rung."""


def _ladder(documents: Iterable[Mapping[str, Any]], game: str) -> dict[str, dict[str, float]]:
    held = list(documents)
    rungs = [
        LADDER.index("parsed" if each.get("status") == "written" else each.get("status", "parsed"))
        for each in held
    ]
    return {
        game: {
            f"items_{name}": sum(rung >= place for rung in rungs) / max(len(rungs), 1)
            for place, name in enumerate(LADDER)
        }
    }


def discard(staged_release: Staged) -> None:
    """Set a staged release aside so that it is never published, keeping its version taken."""
    target = staged_release.path.with_name(staged_release.path.name + DISCARDED)
    if not staged_release.path.is_dir():
        raise Unreadable(staged_release.path, "is not a staged release")
    shutil.rmtree(target, ignore_errors=True)
    staged_release.path.rename(target)
