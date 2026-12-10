"""The release modules' smaller parts.

They are contracts, coverage, buckets, the stand-in Zenodo, and rehearsal.
"""

import json
from dataclasses import replace
from datetime import UTC, date, datetime

import httpx
import pytest

import riffle.releases
from riffle.captures.log import Attempt
from riffle.common.errors import RiffleError
from riffle.releases import channels, coverage, rehearsal, validation, zenodo
from riffle.releases.zenodo import Failed, StandIn, Zenodo
from tests.unit.releases.test_deposit import METADATA


def test_the_package_loads_its_parts_on_first_use_and_nothing_it_does_not_hold():
    assert riffle.releases.publish.__name__ == "publish"
    with pytest.raises(AttributeError, match="no attribute 'nothing'"):
        riffle.releases.nothing  # noqa: B018


@pytest.fixture
def contracts(tmp_path, monkeypatch):
    """A folder of contracts this checker reads in place of the repository's."""
    monkeypatch.setattr(validation, "CONTRACTS", tmp_path)
    validation.contract.cache_clear()
    yield tmp_path
    validation.contract.cache_clear()


def test_the_checker_judges_types_bounds_lists_and_a_schema_that_allows_nothing(
    contracts,
):
    schema = {
        "type": "object",
        "properties": {
            "count": {"type": "integer", "maximum": 3, "exclusiveMinimum": 0},
            "names": {"type": "array", "minItems": 2, "items": {"type": "string"}},
            "never": False,
            "anything": True,
        },
    }
    (contracts / "bounds.json").write_text(json.dumps(schema))

    found = validation.problems(
        {"count": 4, "names": [1], "never": 1, "anything": 1}, "bounds.json"
    )

    assert found == [
        "$.count is above 3",
        "$.names has fewer than 2 items",
        "$.names[0] is not of type string",
        "$.never is not allowed",
    ]
    assert validation.problems({"count": 0}, "bounds.json") == [
        "$.count is not above 0"
    ]


def test_a_contract_with_an_unknown_keyword_or_a_reference_outside_it_is_refused(
    contracts,
):
    (contracts / "unknown.json").write_text(json.dumps({"anyOf": [{"type": "string"}]}))
    (contracts / "outside.json").write_text(
        json.dumps({"$ref": "https://example.org/other.json"})
    )

    with pytest.raises(RiffleError, match="does not know: anyOf"):
        validation.problems("x", "unknown.json")
    with pytest.raises(RiffleError, match="only references inside the contract"):
        validation.problems("x", "outside.json")


def test_coverage_counts_a_day_by_what_the_attempt_log_says_happened():
    built = [{"source": "s", "feed": "f", "stamp": "2026-12-01T10:00:00Z"}]

    def attempt(day: int, outcome: str) -> Attempt:
        at = datetime(2026, 12, day, 9, tzinfo=UTC)
        return Attempt("s", "f", at, at, outcome, "riffle")

    (found,) = coverage.feeds(
        built, [attempt(2, "not_modified"), attempt(3, "error")], date(2026, 12, 4)
    )

    assert [
        found[name]
        for name in ("published", "not_published", "fetch_failed", "not_fetched")
    ] == [
        1,
        1,
        1,
        1,
    ]


def test_a_bucket_refuses_a_path_outside_it_and_says_when_rclone_is_missing_or_fails(
    tmp_path,
):
    with pytest.raises(RiffleError, match="not a path inside a bucket"):
        channels.Folder(tmp_path).get("../outside")
    with pytest.raises(RiffleError, match="is not installed"):
        channels.Rclone("r2:riffle-data", command=str(tmp_path / "no-rclone")).get(
            "index.json"
        )
    with pytest.raises(channels.Refused, match="lsjson failed"):
        channels.Rclone("r2:riffle-data", command="false").get("index.json")


@pytest.fixture
def api(tmp_path):
    stand_in = StandIn(tmp_path / "zenodo")
    return Zenodo(stand_in.base, stand_in.token, transport=stand_in), stand_in


def test_the_stand_in_answers_what_it_cannot_serve_as_zenodo_would(api, monkeypatch):
    client, stand_in = api
    done = client.reserve(METADATA)
    client.upload(done.id, "manifest.json", b"{}")
    client.publish(done.id)
    draft = client.reserve(METADATA)
    raw = httpx.Client(
        transport=stand_in, headers={"Authorization": f"Bearer {stand_in.token}"}
    )
    host = stand_in.base.removesuffix("/api")
    asked = {
        ("GET", "/elsewhere"): 404,
        ("GET", "/api/records/99/files/x/content"): 404,
        ("GET", "/api/deposit/depositions"): 405,
        ("GET", "/api/deposit/depositions/99"): 404,
        ("PATCH", f"/api/deposit/depositions/{done.id}"): 405,
        ("PUT", "/api/files/99/x"): 404,
        ("DELETE", f"/api/deposit/depositions/{done.id}/files/manifest.json"): 400,
        ("POST", f"/api/deposit/depositions/{done.id}/actions/publish"): 400,
        ("POST", f"/api/deposit/depositions/{done.id}/actions/other"): 404,
        ("POST", f"/api/deposit/depositions/{draft.id}/actions/newversion"): 400,
    }

    answered = {
        (method, route): raw.request(method, host + route).status_code
        for method, route in asked
    }
    changed = raw.put(
        f"{host}/api/deposit/depositions/{done.id}", json={"metadata": {}}
    )
    monkeypatch.setattr(zenodo, "MOST_FILES", 0)

    assert answered == asked and changed.status_code == 400
    with pytest.raises(Failed, match="at most 0 files"):
        client.upload(draft.id, "manifest.json", b"{}")
    with pytest.raises(Failed, match="has no file"):
        client.download(99, "manifest.json")


def test_zenodo_out_of_reach_is_said():
    with pytest.raises(Failed, match="could not be reached"):
        Zenodo("http://127.0.0.1:1/api", "a token").reserve(METADATA)


def test_rehearsal_finds_a_version_listed_twice_one_with_no_doi_and_an_unreadable_one(
    at,
):
    record = at.publisher.zenodo.reserve(METADATA)
    at.publisher.zenodo.upload(record.id, "manifest.json", b"{}")
    at.publisher.zenodo.publish(record.id)
    listed = {
        "version": "0.20261201.0",
        "channel": "deposit",
        "doi": record.doi,
        "manifest_url": "a/manifest.json",
    }
    bare = {
        "version": "0.20261201.1",
        "channel": "deposit",
        "manifest_url": "b/manifest.json",
    }
    at.publisher.public.put(
        "index.json",
        json.dumps({"datasets": {"catalog": [listed, listed, bare]}}).encode(),
    )

    def reader(path: str):
        raise RiffleError(f"{path} does not read")

    found = rehearsal.problems(
        at.publisher, reader, {"0.20261201.0": record.id}, "catalog", whole=True
    )

    assert found[:2] == [
        "a version is listed twice",
        "0.20261201.0 is listed and does not read: a/ does not read",
    ]
    assert "0.20261201.1 is listed without a DOI" in found
    assert "0.20261201.1 is listed while its record is not published" in found
    assert any(
        each.startswith("0.20261201.0's copy at Zenodo does not read") for each in found
    )
    with pytest.raises(RiffleError, match="needs Zenodo"):
        rehearsal.rehearse(lambda: None, replace(at.publisher, zenodo=None), reader)
