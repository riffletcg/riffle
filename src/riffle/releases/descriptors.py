"""The files that describe a release, each rendered from the dataset's one description.

A dataset's description is kept in curation (``datasets/<dataset>.toml``: its title,
summary, creators, keywords, licence, cadence, contact, and caveats). Everything else a
descriptor says comes from the release's manifest, so the README, the datasheet, the
citation file, Croissant, and Data Package cannot say different things. The provenance
statement is an in-toto statement with SLSA's provenance predicate, naming the release's
files by digest and the public inputs, the code, and the image it was built from;
private inputs only by count.
"""

import json
import shlex
from collections.abc import Mapping, Sequence
from typing import Any

from riffle.releases.signing import Identity

PUBLIC = "https://data.riffle.gg"
SLSA = "https://slsa.dev/provenance/v1"
STATEMENT = "https://in-toto.io/Statement/v1"
BUILDER = "https://riffle.gg/builders/release-host"
LEVEL = (
    "SLSA Build L1: the provenance exists and says how the release was built; "
    "the builder is Riffle's own release host, not a hosted build platform"
)
COVERS = (
    "Riffle's own contribution: its ids, the structure of its tables, the mappings "
    "between sources, its corrections, and the values it computes. Material from other "
    "sources is not covered; it is listed under attributions with the terms it is used "
    "under."
)
PERSON = "player_id"
PEOPLE = {
    "pseudonyms": "Players appear only as keyed pseudonyms, never by name or handle.",
    "handles": "Players appear by the handle each source published with their results, "
    "beside the keyed pseudonym the public releases carry. This dataset is held in the "
    "private channel alone, for the service, which shows a handle only where its "
    "source allows it.",
}
"""What a README says of the players its tables name: pseudonym alone, or handle too."""


def where(manifest: Mapping[str, Any]) -> str:
    """Return a release's address in the public bucket, or path in the private one."""
    prefix = "latest/" if manifest["channel"] == "latest" else ""
    return f"{prefix}{manifest['dataset']}/{manifest['version']}/"


def _doi_url(doi: str) -> str:
    return f"https://doi.org/{doi}"


def _name(creator: Mapping[str, str]) -> str:
    return " ".join(
        part
        for part in (creator.get("given-names"), creator.get("family-names"))
        if part
    )


def _quoted(text: str) -> str:
    return json.dumps(text, ensure_ascii=False)


def citation(manifest: Mapping[str, Any], description: Mapping[str, Any]) -> str:
    """Return the dataset's CITATION.cff."""
    lines = [
        "cff-version: 1.2.0",
        "message: "
        + _quoted(
            "If you use this dataset, please cite it as below, by its version and DOI."
        ),
        "type: dataset",
        f"title: {_quoted(description['title'])}",
        f"version: {_quoted(manifest['version'])}",
        f"date-released: {_quoted(manifest['created'][:10])}",
        f"abstract: {_quoted(description['summary'])}",
        f"license: {_quoted(manifest['license']['spdx'])}",
        f"url: {_quoted(PUBLIC + '/' + where(manifest))}",
        "authors:",
    ]
    for creator in description["creators"]:
        for number, (key, value) in enumerate(creator.items()):
            lines.append(f"{'  - ' if number == 0 else '    '}{key}: {_quoted(value)}")
    if manifest.get("doi"):
        lines.append(f"doi: {_quoted(manifest['doi'])}")
    if description.get("keywords"):
        lines += [
            "keywords:",
            *(f"  - {_quoted(word)}" for word in description["keywords"]),
        ]
    if manifest.get("predecessor_doi"):
        lines += [
            "identifiers:",
            "  - type: doi",
            f"    value: {_quoted(manifest['predecessor_doi'])}",
            f"    description: {_quoted('the version before this one')}",
        ]
    return "\n".join(lines) + "\n"


def datapackage(
    manifest: Mapping[str, Any], description: Mapping[str, Any]
) -> dict[str, Any]:
    """Return the dataset's Data Package descriptor (version 2)."""
    package: dict[str, Any] = {
        "$schema": "https://datapackage.org/profiles/2.0/datapackage.json",
        "name": manifest["dataset"],
        "title": description["title"],
        "description": description["summary"],
        "version": manifest["version"],
        "created": manifest["created"],
        "keywords": list(description.get("keywords", ())),
        "licenses": [
            {"name": manifest["license"]["spdx"], "path": manifest["license"]["url"]}
        ],
        "contributors": [
            {"title": _name(creator), "roles": ["creator"]}
            for creator in description["creators"]
        ],
        "sources": [
            {"title": each["source"], "path": each["url"]}
            if each.get("url")
            else {"title": each["source"]}
            for each in manifest["attributions"]
        ],
        "resources": [
            {
                "name": table["table"],
                "path": table["path"],
                "format": "parquet",
                "mediatype": "application/vnd.apache.parquet",
                "bytes": table["bytes"],
                "hash": f"sha256:{table['sha256']}",
                "schema": manifest["schemas"][table["table"]],
            }
            for table in manifest["tables"]
        ],
    }
    if manifest.get("doi"):
        package["id"] = _doi_url(manifest["doi"])
    return package


_CROISSANT_CONTEXT = {
    "@language": "en",
    "@vocab": "https://schema.org/",
    "citeAs": "cr:citeAs",
    "column": "cr:column",
    "conformsTo": "dct:conformsTo",
    "cr": "http://mlcommons.org/croissant/",
    "data": {"@id": "cr:data", "@type": "@json"},
    "dataType": {"@id": "cr:dataType", "@type": "@vocab"},
    "dct": "http://purl.org/dc/terms/",
    "extract": "cr:extract",
    "field": "cr:field",
    "fileObject": "cr:fileObject",
    "recordSet": "cr:recordSet",
    "sc": "https://schema.org/",
    "source": "cr:source",
}
_TYPES = {
    "utf8": "sc:Text",
    "bool": "sc:Boolean",
    "int": "sc:Integer",
    "floatingpoint": "sc:Float",
    "date": "sc:Date",
    "timestamp": "sc:DateTime",
    "decimal": "sc:Float",
}


def croissant(
    manifest: Mapping[str, Any],
    description: Mapping[str, Any],
    schemas: Mapping[str, Mapping[str, Any]],
) -> dict[str, Any]:
    """Return the dataset's Croissant description (version 1.0)."""
    files = [
        {
            "@type": "cr:FileObject",
            "@id": table["path"],
            "name": table["path"],
            "contentUrl": table["path"],
            "contentSize": f"{table['bytes']} B",
            "encodingFormat": "application/x-parquet",
            "sha256": table["sha256"],
        }
        for table in manifest["tables"]
    ]
    records = [
        {
            "@type": "cr:RecordSet",
            "@id": table["table"],
            "name": table["table"],
            "field": [
                {
                    "@type": "cr:Field",
                    "@id": f"{table['table']}/{column['name']}",
                    "name": column["name"],
                    "dataType": _TYPES.get(column["type"]["name"], "sc:Text"),
                    "source": {
                        "fileObject": {"@id": table["path"]},
                        "extract": {"column": column["name"]},
                    },
                }
                for column in schemas[table["table"]]["fields"]
            ],
        }
        for table in manifest["tables"]
    ]
    held = {
        "@context": _CROISSANT_CONTEXT,
        "@type": "sc:Dataset",
        "conformsTo": "http://mlcommons.org/croissant/1.0",
        "name": manifest["dataset"],
        "description": description["summary"],
        "license": manifest["license"]["url"],
        "url": f"{PUBLIC}/{where(manifest)}",
        "version": manifest["version"],
        "datePublished": manifest["created"],
        "creator": [
            {"@type": "sc:Person", "name": _name(creator)}
            for creator in description["creators"]
        ],
        "keywords": list(description.get("keywords", ())),
        "citeAs": f"{description['title']}, version {manifest['version']}"
        + (f", {_doi_url(manifest['doi'])}" if manifest.get("doi") else ""),
        "distribution": files,
        "recordSet": records,
    }
    if manifest.get("doi"):
        held["identifier"] = _doi_url(manifest["doi"])
    return held


def _notices(manifest: Mapping[str, Any]) -> list[str]:
    lines = []
    for each in manifest["attributions"]:
        lines.append(
            f"- {each['source']}: {each['text']} Used under {each['used_under']}."
        )
        lines += [f"  {notice}" for notice in each.get("notices", ())]
    return lines or ["- None: every column is Riffle's own."]


def readme(
    manifest: Mapping[str, Any],
    description: Mapping[str, Any],
    trust: Identity,
    people: str,
) -> str:
    """Return the release's README.

    It says what the release is and how to verify and cite it, and gives its notices.

    Args:
        manifest: The release's manifest.
        description: The dataset's description.
        trust: The identity the release's signatures are checked against.
        people: How its tables name players, from ``PEOPLE``; empty when they name none.
    """
    doi = (
        f" DOI {manifest['doi']} ({_doi_url(manifest['doi'])})."
        if manifest.get("doi")
        else ""
    )
    lines = [
        f"# {description['title']}, version {manifest['version']}",
        "",
        description["summary"],
        "",
        f"Channel: {manifest['channel']}.{doi} Built by build {manifest['build_id']}.",
        "",
        "## Verify",
        "",
        "`SHA256SUMS` lists the SHA-256 of every file here, and `manifest.json` and "
        "`SHA256SUMS` are each signed keylessly, with a Sigstore bundle beside each; "
        "`provenance.intoto.json` is attested the same way. Check a signature with:",
        "",
        "```",
        "cosign verify-blob --bundle SHA256SUMS.sigstore.json "
        f"{shlex.join(trust.options())} SHA256SUMS",
        "sha256sum --check SHA256SUMS",
        "```",
        "",
        "or run `riffle release read` on this folder or its address, which does both "
        "and checks the manifest.",
        "",
        "## Cite",
        "",
        "Cite this release by its version and DOI, from `CITATION.cff`.",
        "",
        "## Licence and notices",
        "",
        f"Riffle's own contribution is under {manifest['license']['spdx']} "
        f"({manifest['license']['url']}). {COVERS}",
        "",
        *_notices(manifest),
    ]
    if people:
        lines += [
            "",
            "## Players",
            "",
            f"{people} A player who wants their rows withdrawn writes to "
            f"{description['contact']}; the next version leaves them out.",
        ]
    return "\n".join(lines) + "\n"


def datasheet(
    manifest: Mapping[str, Any],
    description: Mapping[str, Any],
    about: Mapping[str, str],
    changes: Sequence[str],
) -> str:
    """Return the datasheet.

    It says why the dataset exists, what is in it and missing, and how it is kept.

    Args:
        manifest: The release's manifest.
        description: The dataset's description.
        about: What one row of each table is, by table.
        changes: The changelog's lines against the predecessor.
    """
    inputs = manifest["inputs"]
    period = (
        f"{min(each['first_stamp'] for each in inputs)} to "
        f"{max(each['last_stamp'] for each in inputs)}"
        if inputs
        else "no captures; the dataset is made from other releases or from Riffle's "
        "own files"
    )
    counted = (
        "expected",
        "published",
        "not_published",
        "not_fetched",
        "fetch_failed",
        "excluded_by_terms",
    )
    coverage = [
        f"| {each['source']} | {each['feed']} | {each['from']} to {each['to']} | "
        + " | ".join(str(each[name]) for name in counted)
        + " |"
        for each in manifest["coverage"]["feeds"]
    ]
    environment = manifest["environment"]
    code = environment["code"]
    lines = [
        f"# Datasheet: {manifest['dataset']} {manifest['version']}",
        "",
        "## Motivation",
        "",
        description["summary"],
        "",
        f"Made by {', '.join(_name(creator) for creator in description['creators'])}.",
        "",
        "## Composition",
        "",
        "| Table | One row is | Rows |",
        "|---|---|---|",
        *(
            f"| {table['table']} | {about.get(table['table'], '')} | {table['rows']} |"
            for table in manifest["tables"]
        ),
        "",
        f"Inputs from {period}.",
        "",
        "Coverage per feed, in days:",
        "",
        "| Source | Feed | Period | Expected | Published | Not published | Not fetched "
        "| Fetch failed | Excluded by terms |",
        "|---|---|---|---|---|---|---|---|---|",
        *coverage,
        "",
        "Held back from this release: "
        + (
            ", ".join(each["source"] for each in manifest["coverage"]["excluded"])
            or "nothing"
        )
        + ". A value a source does not carry is empty, never zero.",
        "",
        "Third-party material, with the terms it is used under:",
        "",
        *_notices(manifest),
        "",
        "## Collection process and preprocessing",
        "",
        f"Built from captures by build {manifest['build_id']}, at {code['repository']} "
        f"tag {code['tag']} (commit {code['commit']}), in the image "
        f"{environment['image']} with {environment['threads']} thread(s). Anyone can "
        "verify it; anyone who rebuilds in that image gets the same bytes, and "
        "elsewhere the content digests say whether any value differs.",
        "",
        "## Uses",
        "",
        *(f"- {caveat}" for caveat in description.get("caveats", ())),
        "- Not for identifying people, nor for anything the sources' terms forbid.",
        "",
        "## Distribution",
        "",
        f"{PUBLIC}/{where(manifest)}"
        + (f"; DOI {manifest['doi']}" if manifest.get("doi") else "")
        + ".",
        f"Licence of Riffle's contribution: {manifest['license']['spdx']}.",
        "",
        "## Maintenance",
        "",
        f"Released {description['cadence']}. Contact: {description['contact']}.",
        "",
        "## Changes since the version before",
        "",
        *(changes or ["This is the first version."]),
    ]
    return "\n".join(lines) + "\n"


def provenance(
    manifest: Mapping[str, Any],
    subjects: Mapping[str, str],
    private: int,
    finished: str,
) -> dict[str, Any]:
    """Return the provenance statement of a release.

    Args:
        manifest: The release's manifest.
        subjects: Every file the statement covers, by path, with its SHA-256.
        private: How many of the build's inputs the release does not name.
        finished: When staging finished.
    """
    code = manifest["environment"]["code"]
    image, _, digest = manifest["environment"]["image"].partition("@sha256:")
    resolved: list[dict[str, Any]] = [
        {"uri": capture["url"], "digest": {"sha256": capture["sha256"]}}
        for each in manifest["inputs"]
        for capture in each.get("public_captures", ())
    ]
    resolved += [
        {
            "uri": f"git+{code['repository']}@refs/tags/{code['tag']}",
            "digest": {"gitCommit": code["commit"]},
        },
        {"uri": f"oci://{image}", "digest": {"sha256": digest}},
    ]
    if manifest["environment"].get("curation_commit"):
        resolved.append(
            {
                "name": "curation",
                "digest": {"gitCommit": manifest["environment"]["curation_commit"]},
            }
        )
    if private:
        resolved.append({"name": "inputs not named", "annotations": {"count": private}})
    return {
        "_type": STATEMENT,
        "subject": [
            {"name": path, "digest": {"sha256": digest}}
            for path, digest in sorted(subjects.items())
        ],
        "predicateType": SLSA,
        "predicate": {
            "buildDefinition": {
                "buildType": (
                    f"{code['repository']}/blob/{code['commit']}"
                    "/docs/how-to/publish-a-release.md"
                ),
                "externalParameters": {
                    "dataset": manifest["dataset"],
                    "version": manifest["version"],
                    "channel": manifest["channel"],
                    "build_id": manifest["build_id"],
                },
                "resolvedDependencies": resolved,
            },
            "runDetails": {
                "builder": {"id": BUILDER},
                "metadata": {
                    "invocationId": manifest["build_id"],
                    "startedOn": manifest["created"],
                    "finishedOn": finished,
                },
            },
        },
    }
