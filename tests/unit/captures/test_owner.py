import os
from datetime import UTC, datetime

from riffle import captures
from riffle.captures import records
from riffle.common import hashing

CSV = b"Name,Set code,Quantity\nIsland,M21,4\n"
CHANGED = datetime(2026, 11, 30, 18, 30, tzinfo=UTC)


def export(tmp_path, body=CSV, name="ManaBox_Collection.csv"):
    path = tmp_path / name
    path.write_bytes(body)
    os.utime(path, (CHANGED.timestamp(), CHANGED.timestamp()))
    return path


def test_a_file_handed_over_is_kept_whole_in_the_owners_store(tmp_path):
    written = captures.add(export(tmp_path), "manabox", root=tmp_path / "data")

    capture = written.capture
    assert written.fresh
    assert (capture.store, capture.source, capture.feed) == ("captures-owner", "manabox", "collection")
    assert (capture.kind, capture.mime, capture.capturer) == (records.RESOURCE, "text/csv", "owner")
    assert (capture.stamp, capture.basis) == (CHANGED, "the file's modified time")
    assert capture.sha256 == hashing.sha256(CSV)
    assert captures.read(capture, root=tmp_path / "data") == CSV
    assert captures.load(capture, root=tmp_path / "data").fields["Riffle-Note"] == (
        "handed over as ManaBox_Collection.csv"
    )
    assert not (tmp_path / "data" / "captures").exists()


def test_the_same_bytes_handed_over_twice_are_kept_once(tmp_path):
    first = captures.add(export(tmp_path), "manabox", root=tmp_path / "data")
    again = captures.add(export(tmp_path, name="copy.csv"), "manabox", root=tmp_path / "data")
    newer = captures.add(export(tmp_path, CSV + b"Swamp,M21,2\n"), "manabox", root=tmp_path / "data")
    other = captures.add(export(tmp_path), "manabox", "decks", root=tmp_path / "data")

    assert (first.fresh, again.fresh, newer.fresh, other.fresh) == (True, False, True, True)
    assert again.capture == first.capture
    assert len(captures.captures("manabox", "collection", root=tmp_path / "data")) == 2
