"""One record per run, in a standard form: what ran, on what, and what it made.

A run record is an RO-Crate metadata file, ``ro-crate-metadata.json``, in the Process
Run Crate profile of Workflow Run RO-Crate (https://w3id.org/ro/wfrun/process/0.6). It
holds one ``CreateAction`` whose ``instrument`` is the software at its version, whose
``object`` lists what the run read (each input by its digest, each parameter, the seed,
and the generator), and whose ``result`` lists every file the run wrote with its
SHA-256, beside its times, its status, and the platform it ran on. The only person a
record can name is the one who ran it, by an ORCID iD given for the purpose.

A run's id is the SHA-256 of its record in canonical JSON, which is also how the record
is written, so the id is the digest of the file. The record names its outputs by their
paths inside the run's folder, so the id does not depend on where that folder is.

The record is written beside the outputs and copied into the data directory as
``runs/<run id>/ro-crate-metadata.json``, where it is kept for good. The outputs are not
kept there until something cites the run: pinning copies them beside the stored record,
which makes that folder the whole crate.
"""

import math
import platform
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field
from datetime import datetime
from pathlib import Path, PurePosixPath
from typing import Any
from urllib.parse import quote, unquote

from riffle.common import files, hashing, times
from riffle.common.errors import RiffleError, Unreadable

RECORD = "ro-crate-metadata.json"
RO_CRATE = "https://w3id.org/ro/crate/1.3"
PROFILE = "https://w3id.org/ro/wfrun/process/0.6"
CONTEXT = [f"{RO_CRATE}/context", "https://w3id.org/ro/terms/workflow-run/context"]
COMPLETED = "http://schema.org/CompletedActionStatus"
FAILED = "http://schema.org/FailedActionStatus"
# JSON numbers are doubles, which hold every whole number below this exactly.
EXACT = 2**53

type Scalar = str | int | float | bool
type Value = Scalar | Sequence[Scalar]
type Entity = dict[str, Any]


@dataclass(frozen=True)
class Software:
    """The code that ran."""

    name: str
    version: str
    commit: str = ""
    doi: str = ""
    url: str = ""


@dataclass(frozen=True)
class Input:
    """Something a run read, named by a digest.

    A dataset release is named by its manifest's digest, a model or a file by its own.
    """

    name: str
    sha256: str
    version: str = ""
    doi: str = ""
    kind: str = "Dataset"
    """Its schema.org type: ``Dataset`` for a release, ``File`` for a model or file."""


@dataclass(frozen=True)
class Run:
    """One run, as its record tells it."""

    name: str
    description: str
    license: str
    """How the outputs may be used: a licence URL or SPDX identifier, or a sentence."""
    software: Software
    started: datetime
    ended: datetime
    platform: str
    threads: int = 1
    image: str = ""
    """The SHA-256 of the container image, where the run used one."""
    inputs: Sequence[Input] = ()
    parameters: Mapping[str, Value] = field(default_factory=dict)
    seed: int | None = None
    generator: str = ""
    orcid: str = ""
    """The ORCID iD of the person who ran it; no other identity is written."""
    error: str = ""
    """What went wrong, for a run that failed."""


def this_platform() -> str:
    """Describe the interpreter and the system under it, without naming the machine."""
    return (
        f"{platform.python_implementation()} {platform.python_version()}, "
        f"{platform.platform()}"
    )


def record(run: Run, outputs: Mapping[str, str]) -> Entity:
    """Return a run's record: the crate's metadata, as a JSON value.

    Equal runs give equal records: inputs, parameters, and outputs are listed in sorted
    order, whatever order they were given in.

    Args:
        run: The run.
        outputs: The SHA-256 of each file the run wrote, by its path inside the run's
            folder, with forward slashes.

    Raises:
        ValueError: A seed has no generator named, or a value would not survive JSON.
    """
    if run.seed is not None and not run.generator:
        raise ValueError("a run with a seed names the generator the seed went to")
    software, *about_software = _software(run.software)
    by_name = sorted(
        run.inputs, key=lambda item: (item.name, item.version, item.sha256)
    )
    read = [_input(item) for item in by_name]
    read += [
        _property(name, run.parameters[name], "parameter-")
        for name in sorted(run.parameters)
    ]
    if run.seed is not None:
        read += [_property("seed", run.seed), _property("generator", run.generator)]
    wrote = [
        {"@id": quote(path), "@type": "File", "sha256": outputs[path]}
        for path in sorted(outputs)
    ]
    setting = [_property("platform", run.platform), _property("threads", run.threads)]
    action: Entity = {
        "@id": "#run",
        "@type": "CreateAction",
        "name": run.name,
        "description": run.description,
        "instrument": _ref(software),
        "object": _refs(read),
        "result": _refs(wrote),
        "startTime": times.stamp(run.started),
        "endTime": times.stamp(run.ended),
        "actionStatus": {"@id": FAILED if run.error else COMPLETED},
        "environment": _refs(setting),
    }
    others: list[Entity] = []
    if run.error:
        action["error"] = run.error
    if run.orcid:
        others.append({"@id": f"https://orcid.org/{run.orcid}", "@type": "Person"})
        action["agent"] = _ref(others[-1])
    if run.image:
        others.append({"@id": "#image", "@type": "ContainerImage", "sha256": run.image})
        action["containerImage"] = _ref(others[-1])
    descriptor = {
        "@id": RECORD,
        "@type": "CreativeWork",
        "conformsTo": {"@id": RO_CRATE},
        "about": {"@id": "./"},
    }
    root = {
        "@id": "./",
        "@type": "Dataset",
        "name": run.name,
        "description": run.description,
        "datePublished": action["endTime"][:10],
        "license": run.license,
        "conformsTo": {"@id": PROFILE},
        "hasPart": _refs(wrote),
        "mentions": _ref(action),
    }
    profile = {
        "@id": PROFILE,
        "@type": "CreativeWork",
        "name": "Process Run Crate",
        "version": PROFILE.rpartition("/")[2],
    }
    graph = [
        descriptor,
        root,
        profile,
        software,
        *about_software,
        action,
        *read,
        *wrote,
        *setting,
        *others,
    ]
    return {"@context": CONTEXT, "@graph": graph}


def _ref(entity: Entity) -> dict[str, str]:
    return {"@id": entity["@id"]}


def _refs(entities: Sequence[Entity]) -> list[dict[str, str]]:
    return [_ref(entity) for entity in entities]


def _property(name: str, value: Value, kind: str = "") -> Entity:
    """Return a named value as an entity; refuse one JSON would not round-trip."""
    items = value if isinstance(value, list | tuple) else [value]
    if not all(_exact(item) for item in items):
        raise ValueError(
            f"{name} is {value!r}: not text, a number JSON holds exactly, or a list of "
            "them"
        )
    return {
        "@id": f"#{kind}{quote(name, safe='')}",
        "@type": "PropertyValue",
        "name": name,
        "value": value,
    }


def _exact(value: object) -> bool:
    if isinstance(value, int):
        return abs(value) < EXACT
    return isinstance(value, str) or (isinstance(value, float) and math.isfinite(value))


def _software(software: Software) -> list[Entity]:
    """Return the software's entity, then the entity of its commit when it has one."""
    entity: Entity = {
        "@id": "#software",
        "@type": "SoftwareApplication",
        "name": software.name,
        "version": software.version,
    }
    commit = [_property("commit", software.commit)] if software.commit else []
    identifiers = ([_doi(software.doi)] if software.doi else []) + _refs(commit)
    if software.url:
        entity["url"] = software.url
    if identifiers:
        entity["identifier"] = identifiers
    return [entity, *commit]


def _input(item: Input) -> Entity:
    entity = {
        "@id": _doi(item.doi) if item.doi else f"#sha256-{item.sha256}",
        "@type": item.kind,
        "name": item.name,
        "sha256": item.sha256,
    }
    if item.version:
        entity["version"] = item.version
    return entity


def _doi(doi: str) -> str:
    return f"https://doi.org/{doi}"


def run_id(made: Mapping[str, Any]) -> str:
    """Return a record's run id: the SHA-256 of the record in canonical JSON."""
    return hashing.sha256(hashing.canonical(made))


def digests(folder: Path) -> dict[str, str]:
    """Return the SHA-256 of every file under a folder, by its path inside the folder.

    The record itself and hidden files are left out.
    """
    inside = sorted(
        path.relative_to(folder) for path in folder.rglob("*") if path.is_file()
    )
    return {
        path.as_posix(): hashing.sha256(folder / path)
        for path in inside
        if path.as_posix() != RECORD
        and not any(part.startswith(".") for part in path.parts)
    }


def write(run: Run, folder: Path, root: Path | None = None) -> str:
    """Write a run's record beside its outputs and into the store, and return its id.

    Every file under the folder is taken as an output of the run, so the folder holds
    one run's outputs and nothing else.

    Args:
        run: The run.
        folder: Where the run wrote its outputs.
        root: The data directory, when it is not the one in use.
    """
    made = record(run, digests(folder))
    name = run_id(made)
    for crate in (folder, files.layout(root).runs / name):
        files.atomic_write(crate / RECORD, hashing.canonical(made))
    return name


def verify(folder: Path, name: str, *, outputs: bool = True) -> list[str]:
    """Check a folder against the run it should hold, and return what does not match.

    Args:
        folder: A run's folder: its record, with its outputs beside it.
        name: The id the run was cited by.
        outputs: Whether to hash the outputs the record names. A run in the store that
            is not pinned has only its record.

    Returns:
        A sentence for each mismatch; nothing when the record has that id and every
        output has the digest the record gives.

    Raises:
        Unreadable: The folder has no record, or the file is not one.
    """
    made = _read(folder)
    found = run_id(made)
    problems = (
        []
        if found == name
        else [f"the record in {folder} is run {found}, not run {name}"]
    )
    if outputs:
        for path, digest in _outputs(folder, made).items():
            if not (folder / path).is_file():
                problems.append(f"{path} is missing")
            elif (got := hashing.sha256(folder / path)) != digest:
                problems.append(
                    f"{path} has the SHA-256 {got}; the record says {digest}"
                )
    return problems


def pin(folder: Path, root: Path | None = None) -> Path:
    """Keep a cited run's outputs: copy them beside its record in the store.

    Args:
        folder: The run's folder, with its record and its outputs.
        root: The data directory, when it is not the one in use.

    Returns:
        The run's folder in the store, now the whole crate.

    Raises:
        RiffleError: The store does not hold this record, or an output does not match
            it. Nothing is copied.
    """
    made = _read(folder)
    name = run_id(made)
    kept = files.layout(root).runs / name
    problems = verify(kept, name, outputs=False) + verify(folder, name)
    if problems:
        raise RiffleError(f"run {name} is not pinned: {'; '.join(problems)}")
    for path in _outputs(folder, made):
        files.atomic_write(kept / path, (folder / path).read_bytes())
    return kept


def _read(folder: Path) -> Entity:
    made = files.read_json(folder / RECORD)
    if not isinstance(made, dict):
        raise Unreadable(
            folder / RECORD, "is not there" if made is None else "is not a run record"
        )
    return made


def _outputs(folder: Path, made: Mapping[str, Any]) -> dict[str, str]:
    """Return the digest of each output a record names, by path in the run's folder."""
    try:
        entities = {entity["@id"]: entity for entity in made["@graph"]}
        named = {
            unquote(ref["@id"]): entities[ref["@id"]]["sha256"]
            for ref in entities["#run"]["result"]
        }
    except (KeyError, TypeError) as e:
        raise Unreadable(folder / RECORD, f"is not a run record ({e!r})") from e
    outside = [
        path
        for path in named
        if path.startswith("/") or ".." in PurePosixPath(path).parts
    ]
    if outside:
        raise Unreadable(
            folder / RECORD,
            f"names outputs outside the run's folder: {', '.join(outside)}",
        )
    return named
