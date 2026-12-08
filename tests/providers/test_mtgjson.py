import json
import lzma
import re
from datetime import timedelta

import pytest

from riffle.common import hashing
from riffle.sources import Outcome
from riffle.sources.mtgjson import published, unruled
from riffle.sources.state import State
from tests.providers import support
from tests.providers.support import NOW, Site, Store, build, feed

BASE = "https://mtgjson.com/api/v5"
URL = f"{BASE}/Meta.json.xz"
WHOLE = lzma.compress(b'{"meta": {"date": "2026-12-02", "version": "5.2.2+20261202"}}')
SUM = (hashing.sha256(WHOLE) + "  Meta.json.xz\n").encode()
LEFT_OUT = re.compile(r"decks/.*|[A-Z0-9_]+\..*")


def checked() -> Store:
    return Store().keep("Meta.json.xz.sha256", SUM)


def fetch(page, name="Meta.json.xz", url=URL, store=None):
    return support.fetch("mtgjson", name, page, url, store or checked())


@pytest.mark.parametrize("case", support.SHARED)
def test_a_file_comes_to_each_outcome_every_source_shares(case):
    support.shared(
        case, "mtgjson", lambda source: feed(source, "Meta.json.xz"), WHOLE, checked()
    )


def test_a_file_that_matches_its_published_checksum_is_a_list():
    fetched = fetch(WHOLE)

    assert fetched.outcome is Outcome.LIST
    assert fetched.detail == ""


def test_a_file_the_source_does_not_serve_is_empty():
    assert fetch((404, b"Not Found")).outcome is Outcome.EMPTY


def test_a_file_unlike_the_published_bytes_is_partial_as_the_build_may_replace_it():
    other = lzma.compress(b'{"meta": {"date": "2026-12-03"}}')

    fetched = fetch(other)

    assert fetched.outcome is Outcome.PARTIAL
    assert (
        fetched.detail
        == "its SHA-256 is not the published one: the build may be replacing it"
    )


@pytest.mark.parametrize(
    ("body", "why"), [(WHOLE[:-8], "cut off"), (b"<html>busy</html>", "it is not xz")]
)
def test_a_file_that_is_not_whole_xz_is_partial(body, why):
    fetched = fetch(body, store=Store())

    assert fetched.outcome is Outcome.PARTIAL
    assert why in fetched.detail


def test_a_file_with_no_published_checksum_is_kept_and_says_it_was_not_checked():
    fetched = fetch(WHOLE, store=Store())

    assert fetched.outcome is Outcome.LIST
    assert fetched.detail == "kept without a published SHA-256 to check it by"


def test_a_checksum_file_is_a_list_if_it_states_a_checksum_and_partial_if_not():
    url = f"{URL}.sha256"

    assert fetch(SUM, "Meta.json.xz.sha256", url).outcome is Outcome.LIST
    assert (
        fetch(b"<html>busy</html>", "Meta.json.xz.sha256", url).detail
        == "it states no SHA-256"
    )
    assert published(SUM) == hashing.sha256(WHOLE)
    assert published(b"") is None


def test_each_file_is_listed_after_its_checksum_which_it_needs():
    listed = build("mtgjson", Site()).feeds()
    names = [each.name for each in listed]

    assert names[:3] == ["BuildManifest.json", "Meta.json.xz.sha256", "Meta.json.xz"]
    assert feed(build("mtgjson", Site()), "Meta.json.xz").needs == "Meta.json.xz.sha256"
    assert "BuildManifest.json.sha256" not in names
    assert names[-1] == "terms/license"
    assert f"{BASE}/csv/cardIdentifiers.csv.xz" in [each.url for each in listed]


def test_a_file_whose_published_checksum_is_the_kept_one_is_not_asked_for():
    state = State(digests={"Meta.json.xz": hashing.sha256(WHOLE)})
    source = build("mtgjson", Site(), checked(), state)

    assert not source.check(feed(source, "Meta.json.xz")).new
    state.digests["Meta.json.xz"] = "0" * 64
    assert source.check(feed(source, "Meta.json.xz")).new


def test_the_long_price_history_is_refilled_only_now_and_then():
    lately = build(
        "mtgjson",
        Site(),
        Store().keep("AllPrices.json.xz", made=NOW - timedelta(days=10)),
    )
    long_ago = build(
        "mtgjson",
        Site(),
        Store().keep("AllPrices.json.xz", made=NOW - timedelta(days=31)),
    )

    assert not lately.check(feed(lately, "AllPrices.json.xz")).new
    assert long_ago.check(feed(long_ago, "AllPrices.json.xz")).new


def test_of_a_manifests_files_only_those_with_no_rule_are_picked_one_form_each():
    listed = {
        "AllPrintings.json": {"size_bytes": 900},
        "AllPrintings.json.xz": {"size_bytes": 90},
        "NewThing.json": {"size_bytes": 500},
        "NewThing.json.gz": {"size_bytes": 50},
        "NewThing.json.xz": {"size_bytes": 60},
        "NewThing.json.bz2": {"size_bytes": 40},
        "Other.sqlite": {"size_bytes": 700},
        "Other.sqlite.xz": {"size_bytes": 70},
        "Other.sqlite.zip": {},
        "Plain.txt": {"size_bytes": 5},
        "Plain.csv": {"size_bytes": 4},
        "decks/Deck_A.json": {"size_bytes": 1},
        "10E.json": {"size_bytes": 1},
    }

    assert unruled(listed, ["AllPrintings.json.xz"], LEFT_OUT) == [
        "NewThing.json.xz",
        "Other.sqlite.xz",
        "Plain.csv",
    ]


MANIFEST = json.dumps(
    {
        "files": {
            "Meta.json.xz": {},
            "NewThing.json.xz": {"size_bytes": 60},
            "10E.json": {},
        }
    }
).encode()


def test_a_new_manifest_is_kept_and_says_what_has_no_rule_and_what_it_no_longer_lists():
    fetched = fetch(
        MANIFEST, "BuildManifest.json", f"{BASE}/BuildManifest.json", Store()
    )

    assert fetched.outcome is Outcome.LIST
    assert "1 files have no rule yet: NewThing.json.xz" in fetched.detail
    assert "it no longer lists" in fetched.detail
    assert "AllPrintings.json.xz" in fetched.detail
    assert "Meta.json.xz" not in fetched.detail.partition("no longer lists")[2]


def test_a_file_new_to_the_kept_manifest_is_collected_until_it_is_given_a_rule():
    source = build("mtgjson", Site(), Store().keep("BuildManifest.json", MANIFEST))

    new = feed(source, "NewThing.json.xz")

    assert new.url == f"{BASE}/NewThing.json.xz"
    assert new.needs == "NewThing.json.xz.sha256"
