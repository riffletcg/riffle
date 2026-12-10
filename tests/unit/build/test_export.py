"""Writing a table: the same rows give the same bytes, and each has two digests."""

import hashlib
from datetime import UTC, date, datetime
from decimal import Decimal

import duckdb
import pyarrow.parquet as pq
import pytest

from riffle.build import contracts, export
from riffle.build.project import Column, Model
from riffle.common import hashing

MODEL = Model(
    name="prices",
    id="model.riffle.prices",
    game="",
    capability="",
    dataset="market",
    key=("name", "day"),
    schema_version=2,
    columns=(
        Column("name", "varchar", True, "example"),
        Column("day", "date", True, "riffle"),
        Column("amount", "decimal(12, 2)", False, "example"),
        Column("tags", "varchar[]", True, "riffle"),
        Column("seen", "timestamp", True, "riffle"),
    ),
)
ROWS = """
    ('ring', date '2026-12-01', 20.50, ['cheap'], timestamp '2026-12-01 10:05:00'),
    ('bolt', date '2026-12-02', null, [], timestamp '2026-12-02 10:05:00'),
    ('bolt', date '2026-12-01', 1.25, ['cheap', 'red'], timestamp '2026-12-01 10:05:00')
"""


@pytest.fixture
def database():
    with duckdb.connect() as held:
        held.execute("set TimeZone = 'UTC'")
        # A column the contract does not name, and the columns in another order.
        held.execute(
            "create table prices as select seen, tags, name, day, amount, 1 as scratch "
            f"from (values {ROWS}) as rows (name, day, amount, tags, seen)"
        )
        yield held


def test_a_table_is_written_under_its_dataset_in_key_order_with_its_contracts_schema(
    database, tmp_path
):
    written = export.write(database, MODEL, tmp_path)

    found = pq.read_table(tmp_path / "market" / "prices.parquet")
    assert written.path == "market/prices.parquet"
    assert (written.dataset, written.table, written.rows, written.schema_version) == (
        "market",
        "prices",
        3,
        2,
    )
    assert found.schema.equals(contracts.schema(MODEL), check_metadata=True)
    assert found.to_pylist() == [
        {
            "name": "bolt",
            "day": date(2026, 12, 1),
            "amount": Decimal("1.25"),
            "tags": ["cheap", "red"],
            "seen": datetime(2026, 12, 1, 10, 5, tzinfo=UTC),
        },
        {
            "name": "bolt",
            "day": date(2026, 12, 2),
            "amount": None,
            "tags": [],
            "seen": datetime(2026, 12, 2, 10, 5, tzinfo=UTC),
        },
        {
            "name": "ring",
            "day": date(2026, 12, 1),
            "amount": Decimal("20.50"),
            "tags": ["cheap"],
            "seen": datetime(2026, 12, 1, 10, 5, tzinfo=UTC),
        },
    ]


def test_the_same_rows_give_the_same_bytes_however_the_table_held_them(
    database, tmp_path
):
    first = export.write(database, MODEL, tmp_path / "first")
    database.execute(
        "create or replace table prices as select * from prices order by name desc, "
        "day desc"
    )

    second = export.write(database, MODEL, tmp_path / "second")

    assert first == second
    assert (tmp_path / "first" / first.path).read_bytes() == (
        tmp_path / "second" / second.path
    ).read_bytes()


def test_the_first_digest_is_of_the_file_and_the_size_is_the_files(database, tmp_path):
    written = export.write(database, MODEL, tmp_path)

    body = (tmp_path / written.path).read_bytes()
    assert written.sha256 == hashlib.sha256(body).hexdigest()
    assert written.bytes == len(body)


def test_the_second_digest_is_of_the_rows_in_key_order_as_canonical_json(
    database, tmp_path
):
    written = export.write(database, MODEL, tmp_path)

    lines = [
        {
            "name": "bolt",
            "day": "2026-12-01",
            "amount": "1.25",
            "tags": ["cheap", "red"],
            "seen": "2026-12-01T10:05:00Z",
        },
        {
            "name": "bolt",
            "day": "2026-12-02",
            "amount": None,
            "tags": [],
            "seen": "2026-12-02T10:05:00Z",
        },
        {
            "name": "ring",
            "day": "2026-12-01",
            "amount": "20.50",
            "tags": ["cheap"],
            "seen": "2026-12-01T10:05:00Z",
        },
    ]
    expected = hashlib.sha256(
        b"".join(hashing.canonical(line) + b"\n" for line in lines)
    ).hexdigest()
    assert written.content_sha256 == expected


def test_the_content_digest_ignores_what_wrote_the_file_and_the_file_digest_does_not(
    database, tmp_path, monkeypatch
):
    first = export.write(database, MODEL, tmp_path / "first")
    monkeypatch.setitem(export.SETTINGS, "use_dictionary", False)

    second = export.write(database, MODEL, tmp_path / "second")

    assert second.content_sha256 == first.content_sha256
    assert second.sha256 != first.sha256
    again = pq.read_table(tmp_path / "second" / second.path)
    assert export.content(again) == first.content_sha256


def test_a_changed_row_changes_both_digests(database, tmp_path):
    first = export.write(database, MODEL, tmp_path / "first")
    database.execute("update prices set amount = 1.26 where amount = 1.25")

    second = export.write(database, MODEL, tmp_path / "second")

    assert second.content_sha256 != first.content_sha256
    assert second.sha256 != first.sha256


def test_a_table_with_no_rows_is_still_a_file_with_its_schema(database, tmp_path):
    database.execute("delete from prices")

    written = export.write(database, MODEL, tmp_path)

    assert written.rows == 0
    assert written.content_sha256 == hashlib.sha256(b"").hexdigest()
    assert pq.read_schema(tmp_path / written.path).equals(
        contracts.schema(MODEL), check_metadata=True
    )


def test_every_setting_of_the_writer_is_pinned_and_the_file_was_written_with_them(
    database, tmp_path
):
    written = export.write(database, MODEL, tmp_path)

    described = pq.read_metadata(tmp_path / written.path)
    assert set(export.SETTINGS) == {
        "version",
        "data_page_version",
        "compression",
        "compression_level",
        "use_dictionary",
        "write_statistics",
        "write_page_index",
        "row_group_size",
        "data_page_size",
        "store_schema",
    }
    assert described.format_version == export.SETTINGS["version"]
    assert described.row_group(0).column(0).compression == "ZSTD"
    assert described.num_row_groups == 1


def test_a_required_column_with_an_empty_value_is_not_written(database, tmp_path):
    database.execute("update prices set seen = null where name = 'ring'")

    with pytest.raises(ValueError, match="'seen' with null values to non-nullable"):
        export.write(database, MODEL, tmp_path)
