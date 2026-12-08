"""fsck: what a crash or bad disk leaves, described and, where possible, repaired."""

from dataclasses import replace
from datetime import timedelta

import pytest

from riffle import captures
from riffle.captures import checking, places
from riffle.captures.writing import COLLECTOR, Writer
from riffle.common import files
from riffle.sources.contract import Outcome
from tests.providers.support import NOW
from tests.unit.captures.support import fetched

URL = "https://lists.example/prices"
HOUR = timedelta(hours=1)
FILE = "warc/example/2026/12/example-20261202T120000Z-0.warc.gz"


def keep(root, body: bytes, at=NOW):
    with Writer(files.layout(root), "example", places.PUBLIC, COLLECTOR) as held:
        return held.exchange("prices", fetched(URL, body, at), at, at).capture


@pytest.fixture
def store(tmp_path):
    keep(tmp_path, b"first")
    keep(tmp_path, b"second", NOW + HOUR)
    return tmp_path


def kinds(report) -> list[str]:
    return [finding.kind for finding in report.findings]


def test_a_sound_store_has_nothing_to_find(store):
    report = captures.fsck(root=store)

    assert report.ok
    assert (report.files, report.records, report.captures, report.attempts) == (
        1,
        4,
        2,
        2,
    )
    assert report.findings == []


def test_a_run_killed_between_the_record_and_its_index_line_is_described_and_repaired(
    store, monkeypatch
):
    def killed(path, line):
        raise KeyboardInterrupt

    monkeypatch.setattr(files, "append_line", killed)
    with pytest.raises(KeyboardInterrupt):
        keep(store, b"third", NOW + 2 * HOUR)
    monkeypatch.undo()

    found = captures.fsck(root=store)

    assert kinds(found) == [checking.UNINDEXED]
    assert str(found.findings[0]).startswith(
        f"captures/{FILE}: the record of prices at byte "
    )
    assert str(found.findings[0]).endswith("has no index line")
    assert len(captures.captures("example", root=store)) == 2
    assert captures.fsck(root=store).findings == found.findings, (
        "a check changes nothing"
    )

    repaired = captures.fsck(root=store, repair=True)

    assert repaired.ok
    assert [finding.repaired for finding in repaired.findings] == [True]
    assert captures.fsck(root=store).findings == []
    assert (
        captures.read(captures.captures("example", root=store)[-1], root=store)
        == b"third"
    )


def test_the_next_writer_gives_a_stranded_record_its_line_and_says_so(
    store, monkeypatch
):
    monkeypatch.setattr(
        files,
        "append_line",
        lambda path, line: (_ for _ in ()).throw(KeyboardInterrupt),
    )
    with pytest.raises(KeyboardInterrupt):
        keep(store, b"third", NOW + 2 * HOUR)
    monkeypatch.undo()

    with Writer(files.layout(store), "example", places.PUBLIC, COLLECTOR) as held:
        again = held.exchange(
            "prices", fetched(URL, b"third", NOW), NOW + 3 * HOUR, NOW + 3 * HOUR
        )

    assert again.attempt.outcome == "unchanged", (
        "the stranded record is the feed's last capture"
    )
    assert (
        len(held.notes) == 1 and "had no index line, and has one now" in held.notes[0]
    )
    assert captures.fsck(root=store).ok


def test_a_record_cut_off_as_it_was_written_is_moved_aside_and_nothing_whole_is_lost(
    store,
):
    file = store / "captures" / FILE
    whole = file.read_bytes()
    file.write_bytes(whole + whole[:100])

    found = captures.fsck(root=store)

    assert kinds(found) == [checking.TORN]
    assert "are not a whole record" in found.findings[0].detail

    repaired = captures.fsck(root=store, repair=True)

    (aside,) = file.parent.glob("*.torn-*")
    assert repaired.ok
    assert file.read_bytes() == whole
    assert aside.read_bytes() == whole[:100], (
        "what was cut off is kept, beside the file"
    )
    assert len(captures.captures("example", root=store)) == 2


def test_a_record_that_fails_its_digest_is_found_and_never_repaired(store):
    file = store / "captures" / FILE
    capture = captures.captures("example", root=store)[0]
    damaged = bytearray(file.read_bytes())
    damaged[capture.offset + 40 : capture.offset + 48] = bytes(8)
    file.write_bytes(damaged)

    found = captures.fsck(root=store, repair=True)

    assert kinds(found) == [checking.DAMAGED], (
        "the capture after the damaged one is still read and sound"
    )
    assert (
        found.findings[0].detail
        == f"bytes {capture.offset:,} to {capture.end:,} cannot be read: it does not "
        "unpack"
    )
    assert not any(finding.repaired for finding in found.findings)
    assert bytes(damaged) == file.read_bytes()


def test_an_index_line_and_an_attempt_line_whose_record_is_gone_are_found(store):
    (store / "captures" / FILE).unlink()

    found = captures.fsck(root=store)

    assert kinds(found) == [checking.LOST, checking.LOST]
    assert "names a file that is not there" in found.findings[0].detail


def test_an_attempt_line_that_names_a_record_the_index_does_not_hold_is_dangling(store):
    journal = store / "captures/index/example/2026/12.journal"
    first, second = journal.read_text().splitlines()
    journal.write_text(first + "\n")

    found = captures.fsck(root=store)

    assert sorted(kinds(found)) == [checking.DANGLING, checking.UNINDEXED]
    assert "names the record" in next(
        f.detail for f in found.findings if f.kind == checking.DANGLING
    )

    assert captures.fsck(root=store, repair=True).ok
    assert journal.read_text().splitlines() == [first, second]


def test_a_sorted_index_out_of_step_with_its_journal_is_sorted_again(tmp_path):
    keep(tmp_path, b"old", NOW - 40 * 24 * HOUR)
    keep(tmp_path, b"new")
    held = places.store(files.layout(tmp_path), places.PUBLIC)
    ordered = held.sorted("example", (2026, 10))
    right = ordered.read_text()
    ordered.write_text("")

    found = captures.fsck(root=tmp_path)

    assert kinds(found) == [checking.UNSORTED]
    assert captures.fsck(root=tmp_path, repair=True).ok
    assert ordered.read_text() == right
    assert files.read_lines(ordered) == sorted(
        files.read_lines(held.journal("example", (2026, 10)))
    )


def test_a_line_that_cannot_be_read_and_a_store_of_another_layout_are_found_and_left(
    store,
):
    attempts = store / "captures/attempts/example/2026/12.jsonl"
    attempts.write_text(attempts.read_text() + "not a line\n")
    (store / "captures/layout_version").write_text("9\n")

    found = captures.fsck(root=store, repair=True)

    assert sorted(kinds(found)) == [checking.LAYOUT, checking.UNREADABLE]
    assert not any(finding.repaired for finding in found.findings)
    assert attempts.read_text().endswith("not a line\n")


def test_one_source_can_be_checked_alone(store):
    with Writer(files.layout(store), "other", places.PRIVATE, COLLECTOR) as held:
        held.exchange("prices", fetched(URL, b"theirs", NOW), NOW, NOW)

    assert captures.fsck(root=store).captures == 3
    assert captures.fsck(root=store, source="other").captures == 1
    assert captures.fsck(root=store, source="nobody").files == 0


def throttle(root):
    """Record a 429 for the store's source, keeping its answer in the exchange log."""
    slowed = replace(
        fetched(URL, b"slow down", NOW),
        status_line="HTTP/1.1 429 Too Many",
        outcome=Outcome.THROTTLED,
    )
    with Writer(files.layout(root), "example", places.PUBLIC, COLLECTOR) as held:
        held.exchange("prices", slowed, NOW + 2 * HOUR, NOW + 2 * HOUR)
    return (
        root
        / "captures"
        / "exchanges"
        / "example"
        / "2026"
        / "12"
        / "example-20261202T140000Z-0.warc.gz"
    )


def test_the_exchange_log_is_checked_and_an_answer_cut_off_mid_write_is_moved_aside(
    store,
):
    log = throttle(store)
    whole = log.read_bytes()
    assert captures.fsck(root=store).exchanges == 1

    log.write_bytes(whole + whole[:50])
    found = captures.fsck(root=store)

    assert kinds(found) == [checking.TORN]
    assert (
        found.findings[0].file
        == "exchanges/example/2026/12/example-20261202T140000Z-0.warc.gz"
    )
    assert captures.fsck(root=store, repair=True).ok
    assert log.read_bytes() == whole
    (aside,) = log.parent.glob("*.torn-*")
    assert aside.read_bytes() == whole[:50]


def test_the_next_writer_cuts_a_torn_answer_off_before_it_appends_another(store):
    log = throttle(store)
    whole = log.read_bytes()
    log.write_bytes(whole + whole[:50])

    throttle(store)

    assert captures.fsck(root=store).ok
    assert log.read_bytes().startswith(whole)
    assert len(list(log.parent.glob("*.torn-*"))) == 1


def test_an_attempt_line_whose_answer_is_gone_from_the_exchange_log_is_dangling(store):
    throttle(store).unlink()

    found = captures.fsck(root=store)

    assert kinds(found) == [checking.DANGLING]
    assert "names the answer" in found.findings[0].detail
