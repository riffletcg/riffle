"""The shadow's daily comparison: each feed's publications beside the earlier system's.

They are compared by their bytes.
"""

from datetime import date, datetime, timedelta

import pytest

from riffle.captures import places
from riffle.captures.log import Attempt
from riffle.captures.writing import MIGRATION, RECORDER, Writer
from riffle.common import files, hashing
from riffle.common.errors import Unreadable
from riffle.jobs import comparison, cutover
from tests.providers.support import NOW
from tests.unit.captures.support import fetched

SOURCE, URL = "cardkingdom", "https://api.cardkingdom.com/api/v2/pricelist"
HOUR, DAY = timedelta(hours=1), timedelta(days=1)
TODAY = NOW.date()
MIDNIGHT = datetime(2026, 12, 2, tzinfo=NOW.tzinfo)


def ours(root, feed: str, at: datetime, body: bytes) -> None:
    """Keep a publication the way reading in a recorded exchange keeps it."""
    with Writer(files.layout(root), SOURCE, places.PUBLIC, RECORDER) as writer:
        writer.exchange(feed, fetched(URL, body, at), at, at)


def theirs(
    root, feed: str, at: datetime, body: bytes = b"", outcome: str = "list"
) -> None:
    """Write a line of the earlier system's log as the migration brings it in."""
    sha256 = hashing.sha256(body) if body else None
    with Writer(files.layout(root), SOURCE, places.PUBLIC, MIGRATION) as writer:
        writer.attempt(Attempt(SOURCE, feed, at, at, outcome, MIGRATION, sha256=sha256))


def expect(root, *entries: str) -> None:
    folder = files.layout(root).cutover
    folder.mkdir(parents=True, exist_ok=True)
    (folder / comparison.EXPECTED).write_text("\n".join(entries), encoding="utf-8")


def test_every_feed_the_shadow_holds_gets_evidence_and_it_reads_back(tmp_path):
    ours(tmp_path, "pricelist", NOW - 2 * HOUR, b"first")
    ours(tmp_path, "pricelist", NOW - HOUR, b"second")
    ours(tmp_path, "sealed", NOW, b"sealed")
    theirs(tmp_path, "pricelist", NOW - 3 * HOUR, b"first")
    theirs(tmp_path, "pricelist", NOW - HOUR, b"second")
    theirs(tmp_path, "pricelist", NOW - 400 * DAY, outcome="throttled")
    theirs(tmp_path, "pricelist", NOW - 3 * DAY, outcome="transport")

    done = comparison.compare(TODAY, tmp_path)

    held = cutover.evidence(tmp_path)
    assert held == done.evidence
    assert sorted(held) == ["cardkingdom/pricelist", "cardkingdom/sealed"]
    pricelist = held["cardkingdom/pricelist"]
    assert pricelist.started == MIDNIGHT
    assert pricelist.published == (NOW - 2 * HOUR, NOW - HOUR)
    assert pricelist.clean == (NOW - 2 * HOUR, NOW - HOUR)
    assert pricelist.differences == ()
    assert pricelist.seen == {"list"}
    assert pricelist.logged == {"list", "transport"}, (
        "only the last year of the earlier log counts"
    )
    assert not pricelist.replayed
    assert held["cardkingdom/sealed"].clean == (), (
        "nothing of the earlier system's to judge it against"
    )


def test_a_publication_is_judged_only_while_the_other_side_s_record_of_the_feed_runs(
    tmp_path,
):
    theirs(tmp_path, "pricelist", NOW - 2 * HOUR, b"before")
    ours(tmp_path, "pricelist", NOW - HOUR, b"after their log ends")
    theirs(tmp_path, "pricelist", NOW - 3 * HOUR, b"kept before ours began")

    held = comparison.compare(TODAY, tmp_path).evidence["cardkingdom/pricelist"]

    assert (held.clean, held.differences) == ((), ())


def test_a_difference_outside_the_expected_file_restarts_the_count_one_inside_does_not(
    tmp_path,
):
    ours(tmp_path, "pricelist", NOW - 2 * HOUR, b"served")
    theirs(tmp_path, "pricelist", NOW - 2 * HOUR, b"decoded")
    theirs(tmp_path, "pricelist", NOW, b"")

    found = comparison.compare(TODAY, tmp_path)

    assert found.evidence["cardkingdom/pricelist"].differences == (NOW - 2 * HOUR,)
    assert [(each.side, each.reason) for each in found.differences] == [
        (comparison.EARLIER, ""),
        (comparison.PLATFORM, ""),
    ]
    assert (
        "14 days have not passed since 2026-12-02T10:00:00Z"
        in cutover.parity(found.evidence["cardkingdom/pricelist"], NOW)[0]
    )

    expect(
        tmp_path,
        '[[expected]]\nfeed = "cardkingdom/*"\nside = "platform only"',
        'reason = "the earlier system kept the body decoded"\ndate = 2026-12-01',
        '[[expected]]\nfeed = "cardkingdom/pricelist"\nside = "earlier system only"',
        'reason = "the earlier system kept the body decoded"\ndate = 2026-12-01',
    )
    explained = comparison.compare(TODAY, tmp_path)

    assert explained.evidence["cardkingdom/pricelist"].differences == ()
    assert {each.reason for each in explained.differences} == {
        "the earlier system kept the body decoded"
    }


def test_an_expected_difference_without_a_reason_or_a_date_is_refused(tmp_path):
    expect(
        tmp_path,
        '[[expected]]\nfeed = "cardkingdom/*"\nside = "platform only"\ndate = '
        "2026-12-01",
    )

    with pytest.raises(Unreadable, match="a reason"):
        comparison.compare(TODAY, tmp_path)


def test_comparing_a_day_twice_writes_the_same_bytes_and_keeps_what_the_replay_wrote(
    tmp_path,
):
    ours(tmp_path, "pricelist", NOW - DAY, b"kept")
    theirs(tmp_path, "pricelist", NOW - DAY, b"kept")
    comparison.compare(date(2026, 12, 1), tmp_path)
    path = files.layout(tmp_path).cutover / cutover.EVIDENCE
    path.write_text(
        path.read_text(encoding="utf-8").replace(
            '"replayed": false', '"replayed": true'
        )
    )

    comparison.compare(TODAY, tmp_path)
    first = path.read_bytes()
    ours(tmp_path, "pricelist", NOW + DAY, b"tomorrow's")
    comparison.compare(TODAY, tmp_path)

    assert path.read_bytes() == first
    held = cutover.evidence(tmp_path)["cardkingdom/pricelist"]
    assert (held.started, held.replayed) == (MIDNIGHT - DAY, True)
