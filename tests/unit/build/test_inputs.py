"""A build's captures: chosen by identity, leaving out those curation sets aside."""

import re
import shutil
from datetime import timedelta

import pytest

from riffle import build
from riffle.build import inputs
from riffle.build.project import Feed
from riffle.captures import reading
from riffle.common import times
from tests.build.support import priced
from tests.providers.support import NOW

DAY = timedelta(days=1)
PRICES = Feed("example", "prices__v2", re.compile("prices"), 2, "$.prices[*]", ())
OTHER = Feed("elsewhere", "stock__v1", re.compile("stock"), 1, "$[*]", ())


def set_aside(folder, capture, sha256=None) -> None:
    """Write a curation folder that sets one capture aside."""
    (folder / "exclusions").mkdir(parents=True)
    (folder / "exclusions" / "example.toml").write_text(
        "version = 1\n[[exclusions]]\n"
        f'feed = "{capture.feed}"\nstamp = "{times.stamp(capture.stamp)}"\n'
        f'sha256 = "{sha256 or capture.sha256}"\nreason = "Half the list was '
        'missing."\ndate = 2026-12-02\n',
        encoding="utf-8",
    )


@pytest.fixture
def stored(tmp_path):
    """A store with three captures of one feed, a day apart.

    Their identities come oldest first.
    """
    for n, at in enumerate((NOW - DAY, NOW, NOW + DAY)):
        priced(tmp_path, at, bolt=n)
    return tmp_path, reading.captures("example", root=tmp_path)


def test_a_build_reads_every_capture_of_the_feeds_its_models_cover(stored):
    root, kept = stored

    found = inputs.chosen([PRICES, OTHER], root=root)

    assert [capture.identity for capture in found] == sorted(
        capture.identity for capture in kept
    )
    assert len(found) == 3


def test_the_order_of_the_captures_depends_on_nothing_but_their_identity(stored):
    root, kept = stored
    by_stamp = {
        capture.stamp: capture for capture in inputs.chosen([PRICES], root=root)
    }

    assert list(by_stamp) == sorted(by_stamp)
    assert inputs.written(kept[0]) == {
        "source": "example",
        "feed": "prices",
        "stamp": "2026-12-01T12:00:00Z",
        "sha256": kept[0].sha256,
    }


def test_a_capture_curation_sets_aside_is_left_out_and_stays_in_the_store(
    stored, tmp_path
):
    root, kept = stored
    set_aside(tmp_path / "curated", kept[1])

    found = inputs.chosen([PRICES], root=root, curated=tmp_path / "curated")

    assert [capture.sha256 for capture in found] == [kept[0].sha256, kept[2].sha256]
    assert len(reading.captures("example", root=root)) == 3


def test_an_exclusion_names_one_capture_by_its_whole_identity(stored, tmp_path):
    root, kept = stored
    set_aside(tmp_path / "curated", kept[1], sha256=kept[0].sha256)

    assert len(inputs.chosen([PRICES], root=root, curated=tmp_path / "curated")) == 3


def test_captures_made_at_or_after_a_time_are_left_out(stored):
    root, kept = stored

    found = inputs.chosen([PRICES], until=NOW, root=root)

    assert [capture.sha256 for capture in found] == [kept[0].sha256]


def test_a_store_with_nothing_a_model_reads_is_no_input(stored, tmp_path):
    root, _kept = stored

    with pytest.raises(build.NoInput, match="there is nothing to build from"):
        inputs.chosen([OTHER], root=root)
    with pytest.raises(build.NoInput):
        inputs.chosen([PRICES], root=tmp_path / "empty")


def test_the_captures_a_manifest_lists_are_found_again_by_identity(stored):
    root, kept = stored
    listed = [inputs.written(kept[2]) | {"shape": "0" * 64}, inputs.written(kept[0])]

    found = inputs.named(listed, root=root)

    assert [capture.sha256 for capture in found] == [kept[0].sha256, kept[2].sha256]


def test_a_listed_capture_the_store_no_longer_holds_is_named(stored):
    root, kept = stored
    listed = [inputs.written(capture) for capture in kept]
    shutil.rmtree(root / "captures")

    with pytest.raises(build.NoInput) as lost:
        inputs.named(listed[:2], root=root)

    assert str(lost.value).startswith(
        "the store does not hold 2 of the captures listed: example prices 2026-12-0"
    )
    assert kept[0].sha256 in str(lost.value) and kept[1].sha256 in str(lost.value)
