"""A build's manifest against the schema the contract gives it."""

import json

import jsonschema
import pytest

from riffle import build
from riffle.common import files
from tests.build.support import golden, recorded

SCHEMA = json.loads(
    (files.CONTRACTS / "build-manifest.schema.json").read_text(encoding="utf-8")
)


def check(manifest: dict) -> None:
    jsonschema.Draft202012Validator(
        SCHEMA, format_checker=jsonschema.FormatChecker()
    ).validate(manifest)


def test_the_schema_is_itself_a_schema():
    jsonschema.Draft202012Validator.check_schema(SCHEMA)


@pytest.mark.parametrize("made", [golden, recorded])
def test_a_builds_manifest_is_what_the_schema_allows(made):
    root, done = made()

    check(build.manifest(done.id, root=root))


def test_the_schema_requires_every_part_a_build_writes():
    root, done = golden()

    assert sorted(SCHEMA["required"]) == sorted(build.manifest(done.id, root=root))


@pytest.mark.parametrize(
    "change",
    [
        lambda said: said.pop("inputs"),
        lambda said: said.update(build_id="yesterday"),
        lambda said: said.update(schema_version=2),
        lambda said: said.update(more="than the schema names"),
        lambda said: said["tables"][0].update(sha256="short"),
        lambda said: said["tables"][0].pop("content_sha256"),
        lambda said: said["engine"].pop("duckdb"),
        lambda said: said["quality"]["catalog"].update(held="no"),
    ],
)
def test_a_manifest_that_lacks_a_part_or_has_a_wrong_one_is_refused(change):
    root, done = golden()
    said = build.manifest(done.id, root=root)
    change(said)

    with pytest.raises(jsonschema.ValidationError):
        check(said)
