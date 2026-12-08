import json

import jsonschema
import pytest

from riffle.common.files import CONTRACTS
from riffle.releases import validation
from riffle.releases.validation import INDEX, MANIFEST

SHA = "a" * 64
INDEXED = {
    "index_version": "1.0.0",
    "updated": "2026-12-02T12:00:00Z",
    "serial": 3,
    "expires": "2026-12-09T12:00:00Z",
    "current": {"catalog": {"latest": "0.20261202.0"}},
    "datasets": {
        "catalog": [
            {
                "version": "0.20261202.0",
                "channel": "latest",
                "created": "2026-12-02T12:00:00Z",
                "bytes": 10,
                "manifest_url": "latest/catalog/0.20261202.0/manifest.json",
                "manifest_sha256": SHA,
            }
        ]
    },
}


def entry(**more):
    held = json.loads(json.dumps(INDEXED))
    held["datasets"]["catalog"][0] |= more
    return held


BROKEN = [
    ({**INDEXED, "serial": 0}, "below 1"),
    (entry(channel="deposit"), "lacks doi"),
    (entry(withdrawn="2026-12-03T00:00:00Z"), "lacks reason"),
    (entry(version="2026.12.02"), "does not match"),
    ({**INDEXED, "extra": 1}, "does not name"),
]


def jsonschema_says(document, name):
    return list(
        jsonschema.Draft202012Validator(
            json.loads((CONTRACTS / name).read_text())
        ).iter_errors(document)
    )


def test_a_good_index_passes_both_this_checker_and_jsonschema():
    assert (
        validation.problems(INDEXED, INDEX) == []
        and jsonschema_says(INDEXED, INDEX) == []
    )


@pytest.mark.parametrize(("document", "said"), BROKEN)
def test_a_broken_index_fails_this_checker_where_jsonschema_fails_it(document, said):
    found = validation.problems(document, INDEX)

    assert found and jsonschema_says(document, INDEX)
    assert any(said in each for each in found)


def test_a_manifest_on_a_public_channel_may_carry_no_permission_but_release(at):
    (staged,) = at.stage(at.first).staged
    manifest = json.loads((staged.path / "manifest.json").read_text())
    shown = manifest | {"permissions": [{"source": "scryfall", "permission": "show"}]}
    deposit = manifest | {"channel": "deposit"}
    doi = manifest | {"doi": "10.5072/zenodo.1"}

    assert (
        validation.problems(manifest, MANIFEST)
        == []
        == jsonschema_says(manifest, MANIFEST)
    )
    for broken in (shown, deposit, doi):
        assert validation.problems(broken, MANIFEST) and jsonschema_says(
            broken, MANIFEST
        )
    with pytest.raises(validation.Invalid, match="lacks doi"):
        validation.check(deposit, MANIFEST)
