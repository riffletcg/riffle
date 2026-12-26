"""Pruning: a whole reading of the consented feed deletes the readings before it.

No other source's captures are ever deleted.
"""

import gzip
from dataclasses import replace
from datetime import timedelta

import pytest

from riffle import captures, curation
from riffle.captures import digests, places, records
from riffle.captures.pruning import PRUNABLE, NotPrunable
from riffle.captures.writing import COLLECTOR, Writer
from riffle.common import files
from riffle.sources.consented import TOKEN
from tests.providers.support import NOW, Site, defined
from tests.providers.test_consented import LISTS, PLAY, ROW, page
from tests.unit.captures.support import OCTOBER, Clock, collect, fetched

HOUR = timedelta(hours=1)
CONSENTED = replace(defined("consented"), held="")
WITHDRAWN = "e" * 64
"""The contributor who stops sharing between the first reading and the next."""


@pytest.fixture(autouse=True)
def token(monkeypatch):
    monkeypatch.setenv(TOKEN, "rff-secret")


def shared(*pages: list[str]) -> list[bytes]:
    """Return the play feed's pages, each holding its contributors' rows."""
    return [
        page(
            [ROW | {"contributor": contributor} for contributor in rows],
            f"p{number + 2}" if number + 1 < len(pages) else None,
        )
        for number, rows in enumerate(pages)
    ]


def site(*pages) -> Site:
    """Serve the lists feed as one empty page and the play feed as the pages given."""
    served = {LISTS: page([])}
    for number, body in enumerate(pages):
        served[PLAY if number == 0 else f"{PLAY}&page_token=p{number + 1}"] = body
    return Site(served)


def run(root, clock, *pages):
    """Run the consented collector once over the pages given, then an hour passes."""
    done = collect("consented", site(*pages), root, clock, described=CONSENTED)
    clock.now += HOUR
    return done


def held(root) -> bytes:
    """Return every byte the private store holds, each record file unpacked."""
    found = b""
    for path in sorted((root / places.PRIVATE).rglob("*")):
        if path.is_file():
            raw = path.read_bytes()
            found += gzip.decompress(raw) if ".warc.gz" in path.name else raw
    return found


def kept(root) -> list[tuple[str, int]]:
    """Return each kept capture's feed and the hour it was made."""
    return [
        (capture.feed, capture.at.hour)
        for capture in captures.captures("consented", root=root)
    ]


def test_a_whole_reading_deletes_every_older_page_and_all_that_held_its_rows(tmp_path):
    clock = Clock(NOW)
    first = run(tmp_path, clock, *shared(["a" * 64, WITHDRAWN], ["b" * 64]))
    assert WITHDRAWN.encode() in held(tmp_path)

    second = run(tmp_path, clock, *shared(["a" * 64, "b" * 64]))

    assert first.notices == [] and second.notices == []
    assert kept(tmp_path) == [("lists", 13), ("play", 13)], (
        "the first reading's pages are gone, its second page with them"
    )
    assert WITHDRAWN.encode() not in held(tmp_path)
    assert all(
        attempt.record is None
        for attempt in captures.attempts("consented", root=tmp_path)
        if attempt.started < NOW + HOUR
    ), "the attempts stay on record, naming no record"
    assert captures.fsck(root=tmp_path, source="consented").ok


def test_a_reading_cut_short_keeps_the_one_before_until_a_whole_one_replaces_both(
    tmp_path,
):
    clock = Clock(NOW)
    run(tmp_path, clock, *shared(["a" * 64], [WITHDRAWN]))
    whole = shared(["a" * 64], ["b" * 64])
    cut = (200, whole[1][:40], {"Content-Length": str(len(whole[1]))})

    short = run(tmp_path, clock, whole[0], cut)

    assert short.notices == [
        "play was not read to its last page in this run, so the reading before it "
        "is kept"
    ]
    assert kept(tmp_path) == [
        ("play", 12),
        ("play/2", 12),
        ("lists", 13),
        ("play", 13),
    ], "the lists feed was read whole, and so its reading before is gone"
    (answered,) = [
        attempt
        for attempt in captures.attempts("consented", "play/2", root=tmp_path)
        if attempt.exchange
    ]

    run(tmp_path, clock, *whole)

    assert kept(tmp_path) == [("lists", 14), ("play", 14), ("play/2", 14)]
    assert WITHDRAWN.encode() not in held(tmp_path)
    assert captures.answer(answered, root=tmp_path) is None
    assert captures.fsck(root=tmp_path, source="consented").ok


def test_a_month_s_index_is_written_again_without_the_lines_pruned_or_deleted_with_them(
    tmp_path,
):
    clock = Clock(OCTOBER - HOUR)
    run(tmp_path, clock, *shared(["a" * 64]))
    run(tmp_path, clock, *shared(["b" * 64]))
    store = places.store(files.layout(tmp_path), places.PRIVATE)
    october = (OCTOBER.year, OCTOBER.month)
    assert len(files.read_lines(store.sorted("consented", october))) == 2

    clock.now = NOW
    run(tmp_path, clock, *shared(["c" * 64]))

    assert store.indexed("consented") == [(NOW.year, NOW.month)]
    assert not store.sorted("consented", october).exists()
    assert store.recorded("consented")[-1] == (NOW.year, NOW.month)
    assert captures.fsck(root=tmp_path, source="consented").ok


def test_rows_parsed_from_a_pruned_capture_and_torn_bytes_beside_it_go_too(tmp_path):
    clock = Clock(NOW)
    run(tmp_path, clock, *shared([WITHDRAWN]))
    (old,) = captures.captures("consented", "play", root=tmp_path)
    layout = files.layout(tmp_path)
    parsed = layout.parsed / "consented" / "match_results__v1-0"
    parsed.mkdir(parents=True)
    (parsed / f"{old.sha256}.parquet").write_bytes(WITHDRAWN.encode())
    torn = places.store(layout, places.PRIVATE).warc / f"{old.file}.torn-20261202"
    torn.write_bytes(WITHDRAWN.encode())

    run(tmp_path, clock, *shared(["a" * 64]))

    assert list(parsed.iterdir()) == []
    assert not torn.exists()


def test_a_source_whose_captures_are_pruned_keeps_every_body_whole(tmp_path):
    layout = files.layout(tmp_path)
    body = page([ROW])
    with Writer(layout, "consented", places.PRIVATE, COLLECTOR) as writer:
        for at in (NOW, NOW + HOUR):
            writer.exchange("play", fetched(PLAY, body, at), at, at)

    found = captures.captures("consented", root=tmp_path)

    assert [capture.kind for capture in found] == [records.RESPONSE] * 2


def test_the_consented_journals_are_in_no_digest_since_pruning_shortens_them(tmp_path):
    clock = Clock(NOW)
    run(tmp_path, clock, *shared(["a" * 64]))

    digest = digests.write(NOW.date(), root=tmp_path)

    assert digest.spans == []


@pytest.mark.parametrize("name", sorted({*curation.sources(), "manabox"} - PRUNABLE))
def test_no_other_source_s_captures_can_ever_be_deleted(name, tmp_path):
    layout = files.layout(tmp_path)
    with Writer(layout, name, places.PUBLIC, COLLECTOR) as writer:
        writer.exchange(
            "feed", fetched("https://example.test/", b"kept", NOW), NOW, NOW
        )
        before = captures.captures(name, root=tmp_path)

        with pytest.raises(NotPrunable, match="kept for good"):
            writer.prune("feed", NOW + HOUR)

    assert captures.captures(name, root=tmp_path) == before
