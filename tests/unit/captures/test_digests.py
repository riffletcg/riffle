from datetime import date, timedelta

import pytest

from riffle.captures import digests, places
from riffle.captures.writing import COLLECTOR, Writer
from riffle.common import files, hashing
from riffle.common.errors import Unreadable
from tests.providers.support import NOW
from tests.unit.captures.support import fetched

DAY = date(2026, 12, 2)
JOURNAL = "captures/index/example/2026/12.journal"
HOUR = timedelta(hours=1)


def keep(root, body: bytes, at=NOW, into=places.PUBLIC):
    with Writer(files.layout(root), "example", into, COLLECTOR) as held:
        held.exchange(
            "prices", fetched("https://lists.example/prices", body, at), at, at
        )


def test_a_days_digest_hashes_every_index_line_no_earlier_digest_covers(tmp_path):
    keep(tmp_path, b"1")
    keep(tmp_path, b"2", NOW + HOUR)
    keep(tmp_path, b"secret", into=places.PRIVATE)

    digest = digests.write(DAY, root=tmp_path)

    lines = (tmp_path / JOURNAL).read_text()
    text = (tmp_path / "digests/2026/12/02.txt").read_text().splitlines()
    assert digest.fresh
    assert text[0] == "riffle captures digest, format 1, for 2026-12-02"
    assert text[1] == f"{hashing.sha256(lines.encode())}  {JOURNAL} lines 1-2"
    assert text[2].endswith(
        "  captures-private/index/example/2026/12.journal lines 1-1"
    )
    assert (
        text[3]
        == f"{hashing.sha256(''.join(line + chr(10) for line in text[:3]).encode())}  "
        "total"
    )
    assert "secret" not in "\n".join(text) and "lists.example" not in "\n".join(text)
    assert digests.check(root=tmp_path) == ([digest_as_read(tmp_path)], [])


def digest_as_read(root):
    (read,), _wrong = digests.check(root=root)
    return read


def test_the_next_day_covers_only_what_came_since_and_a_day_is_written_once(tmp_path):
    keep(tmp_path, b"1")
    first = digests.write(DAY, root=tmp_path)
    keep(tmp_path, b"2", NOW + HOUR)

    again = digests.write(DAY, root=tmp_path)
    second = digests.write(date(2026, 12, 3), root=tmp_path)
    empty = digests.write(date(2026, 12, 4), root=tmp_path)

    assert (again.fresh, again.total) == (False, first.total), (
        "a day's digest is never written again"
    )
    assert [(span.first, span.last) for span in second.spans] == [(2, 2)]
    assert empty.spans == []
    assert digests.check(root=tmp_path)[1] == []
    with pytest.raises(
        ValueError, match="already has a digest, so 2026-12-01 can no longer"
    ):
        digests.write(date(2026, 12, 1), root=tmp_path)


def test_a_changed_index_line_and_a_changed_digest_no_longer_check(tmp_path):
    keep(tmp_path, b"1")
    keep(tmp_path, b"2", NOW + HOUR)
    digests.write(DAY, root=tmp_path)
    journal = tmp_path / JOURNAL
    first, second = journal.read_text().splitlines()

    journal.write_text(first.replace("prices", "priced") + "\n" + second + "\n")
    _read, changed = digests.check(root=tmp_path)
    journal.write_text(first + "\n")
    _read, shorter = digests.check(root=tmp_path, day=DAY)
    journal.write_text(first + "\n" + second + "\n")
    path = tmp_path / "digests/2026/12/02.txt"
    path.write_text(path.read_text().replace("lines 1-2", "lines 1-1"))
    _read, edited = digests.check(root=tmp_path)

    assert changed == [
        f"digests/2026/12/02.txt: lines 1 to 2 of {JOURNAL} have changed"
    ]
    assert shorter == [
        f"digests/2026/12/02.txt: {JOURNAL} has 1 lines, and the digest covers 2"
    ]
    assert edited[0] == "digests/2026/12/02.txt: its lines do not hash to its total"
    path.write_text("not a digest\n")
    with pytest.raises(Unreadable, match="is not a digest"):
        digests.check(root=tmp_path)


def test_a_digest_says_whether_a_signature_and_a_timestamp_sit_beside_it(tmp_path):
    keep(tmp_path, b"1")
    digest = digests.write(DAY, root=tmp_path)

    assert (digest.signed, digest.timestamped) == (False, False)

    digest.path.with_name("02.txt.sigstore.json").write_text("{}")
    digest.path.with_name("02.txt.tsr").write_bytes(b"")

    assert (digest.signed, digest.timestamped) == (True, True)
    assert digests.check(root=tmp_path, day=date(2026, 12, 9)) == ([], [])
