"""Readers that are not Riffle's read the store: warcio's own checker, and FastWARC."""

import pytest
from fastwarc.warc import ArchiveIterator, WarcRecordType
from warcio.cli import main as warcio

from riffle import captures
from riffle.captures import places
from tests.unit.captures.support import FIXTURE, fixture_store


@pytest.fixture(scope="module")
def built(tmp_path_factory):
    root = tmp_path_factory.mktemp("store")
    fixture_store(root)
    return root


@pytest.fixture(params=["kept in the repository", "built now"])
def store(request, built):
    return FIXTURE if request.param == "kept in the repository" else built


def record_files(root):
    return sorted(root.glob("captures*/warc/**/*.warc.gz"))


def identities(root):
    return sorted(
        (capture.store, capture.kind, *capture.identity)
        for source in ("example", "manabox")
        for capture in captures.captures(source, root=root)
    )


def test_the_store_holds_every_kind_of_record_in_all_three_stores(store):
    kept = identities(store)

    assert len(record_files(store)) == 5
    assert {entry[0] for entry in kept} == set(places.STORES)
    assert {entry[1] for entry in kept} == {
        "response",
        "revisit",
        "resource",
        "conversion",
    }
    assert kept == identities(FIXTURE), (
        "the writer still makes the captures the kept store holds"
    )


def test_riffles_own_reader_and_check_pass_it(store):
    for source in ("example", "manabox"):
        for capture in captures.captures(source, root=store):
            assert captures.read(capture, root=store) is not None
    report = captures.fsck(root=store)

    assert report.findings == []
    assert (report.files, report.records, report.captures, report.attempts) == (
        5,
        10,
        6,
        6,
    )


def test_warcios_checker_passes_every_record_file(store, capsys):
    with pytest.raises(SystemExit) as ended:
        warcio(["check", "-v", *map(str, record_files(store))])

    assert ended.value.code == 0
    said = capsys.readouterr().out
    assert said.count("digest pass") == 9
    assert said.count("digest present but not checked (revisit)") == 1
    assert "fail" not in said


def test_fastwarc_reads_every_record_and_verifies_both_digests(store):
    kinds = []
    for path in record_files(store):
        with path.open("rb") as f:
            for record in ArchiveIterator(f, parse_http=False):
                assert record.verify_block_digest(), f"{path.name}: {record.record_id}"
        with path.open("rb") as f:
            for record in ArchiveIterator(f, parse_http=True):
                kinds.append(record.record_type)
                # A revisit holds no payload, and a record that is no HTTP message has
                # no payload apart from its block, which was verified above.
                if record.is_http and record.record_type != WarcRecordType.revisit:
                    assert record.verify_payload_digest(), (
                        f"{path.name}: {record.record_id}"
                    )

    assert kinds.count(WarcRecordType.request) == 4
    assert kinds.count(WarcRecordType.response) == 3
    assert (
        kinds.count(WarcRecordType.revisit),
        kinds.count(WarcRecordType.resource),
        kinds.count(WarcRecordType.conversion),
    ) == (1, 1, 1)
