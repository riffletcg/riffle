"""A table's schema for non-dbt readers: the Arrow schema, its JSON form, and drift."""

import json
from dataclasses import replace

import pyarrow as pa
import pytest

from riffle.build import contracts
from riffle.build.project import Column, Model

MODEL = Model(
    name="prices",
    id="model.riffle.prices",
    game="",
    capability="",
    dataset="market",
    key=("name", "day"),
    schema_version=3,
    columns=(
        Column("name", "varchar", True, "example", "The name, as the list gives it."),
        Column("day", "date", True, "riffle"),
        Column("amount", "decimal(12, 2)", False, "example"),
        Column("tags", "varchar[]", False, "riffle"),
        Column("vector", "float[3]", False, "riffle"),
        Column("seen", "timestamp", True, "riffle"),
    ),
    description="Each name's price on a day.",
)
TYPES = {
    "varchar": pa.string(),
    "boolean": pa.bool_(),
    "smallint": pa.int16(),
    "integer": pa.int32(),
    "bigint": pa.int64(),
    "float": pa.float32(),
    "double": pa.float64(),
    "date": pa.date32(),
    "timestamp": pa.timestamp("us", tz="UTC"),
    "decimal(18, 4)": pa.decimal128(18, 4),
    "DECIMAL(9,0)": pa.decimal128(9, 0),
    "varchar[]": pa.list_(pa.string()),
    "integer[][]": pa.list_(pa.list_(pa.int32())),
    "float[384]": pa.list_(pa.float32(), 384),
    "map(varchar, integer)": pa.map_(pa.string(), pa.int32()),
}
SCHEMA = pa.schema([pa.field("tags", pa.list_(pa.field("element", pa.string())))])


@pytest.mark.parametrize(("kind", "expected"), TYPES.items())
def test_each_type_a_released_table_may_have_has_one_arrow_type(kind, expected):
    assert contracts.arrow(kind) == expected


def test_a_lists_member_has_the_name_a_parquet_file_gives_it():
    assert pa.schema([pa.field("tags", contracts.arrow("varchar[]"))]).equals(
        SCHEMA, check_metadata=True
    )


@pytest.mark.parametrize("kind", ["json", "struct(a integer)", "uuid", ""])
def test_a_type_with_no_arrow_type_here_is_refused_by_name(kind):
    with pytest.raises(contracts.Unknown) as refused:
        contracts.arrow(kind)

    assert f"type {kind}" in str(refused.value)


def test_the_schema_says_which_columns_are_required_and_whose_each_value_is():
    schema = contracts.schema(MODEL)

    assert schema.names == ["name", "day", "amount", "tags", "vector", "seen"]
    assert [field.nullable for field in schema] == [
        False,
        False,
        True,
        True,
        True,
        False,
    ]
    assert schema.field("name").metadata == {
        b"origin": b"example",
        b"description": b"The name, as the list gives it.",
    }
    assert schema.field("day").metadata == {b"origin": b"riffle"}


def test_the_schema_names_its_table_its_dataset_its_key_and_its_version():
    assert contracts.schema(MODEL).metadata == {
        b"dataset": b"market",
        b"table": b"prices",
        b"key": b'["name", "day"]',
        b"schema_version": b"3",
        b"description": b"Each name's price on a day.",
    }


def test_the_json_form_is_the_one_arrow_exchanges_schemas_in():
    said = contracts.document(contracts.schema(MODEL))

    by_name = {field["name"]: field for field in said["fields"]}
    assert by_name["name"] == {
        "name": "name",
        "nullable": False,
        "type": {"name": "utf8"},
        "children": [],
        "metadata": [
            {"key": "description", "value": "The name, as the list gives it."},
            {"key": "origin", "value": "example"},
        ],
    }
    assert by_name["day"]["type"] == {"name": "date", "unit": "DAY"}
    assert by_name["amount"]["type"] == {
        "name": "decimal",
        "precision": 12,
        "scale": 2,
        "bitWidth": 128,
    }
    assert by_name["seen"]["type"] == {
        "name": "timestamp",
        "unit": "MICROSECOND",
        "timezone": "UTC",
    }
    assert by_name["tags"]["type"] == {"name": "list"}
    assert by_name["tags"]["children"] == [
        {
            "name": "item",
            "nullable": True,
            "type": {"name": "utf8"},
            "children": [],
            "metadata": [],
        }
    ]
    assert by_name["vector"]["type"] == {"name": "fixedsizelist", "listSize": 3}
    assert by_name["vector"]["children"][0]["type"] == {
        "name": "floatingpoint",
        "precision": "SINGLE",
    }
    assert {"key": "schema_version", "value": "3"} in said["metadata"]


@pytest.mark.parametrize(
    ("kind", "said"),
    [
        (pa.bool_(), {"name": "bool"}),
        (pa.int16(), {"name": "int", "bitWidth": 16, "isSigned": True}),
        (pa.float64(), {"name": "floatingpoint", "precision": "DOUBLE"}),
    ],
)
def test_the_json_form_of_a_plain_type(kind, said):
    assert contracts.document(pa.schema([("value", kind)]))["fields"][0]["type"] == said


def test_an_arrow_type_no_table_may_have_has_no_json_form():
    with pytest.raises(
        contracts.Unknown, match="has no place in a table's schema file"
    ):
        contracts.document(pa.schema([("value", pa.binary())]))


def test_the_files_are_written_one_a_table_and_a_gone_tables_file_is_removed(tmp_path):
    stale = tmp_path / "tables" / "market.gone.json"
    stale.parent.mkdir()
    stale.write_text("{}", encoding="utf-8")

    written = contracts.write([MODEL], tmp_path)

    assert (
        written
        == [tmp_path / "tables" / "market.prices.json"]
        == [contracts.path(MODEL, tmp_path)]
    )
    assert not stale.exists()
    assert json.loads(written[0].read_text(encoding="utf-8")) == contracts.document(
        contracts.schema(MODEL)
    )
    assert contracts.drift([MODEL], tmp_path) == []


def test_drift_names_a_missing_file_a_changed_one_and_one_of_no_table(tmp_path):
    contracts.write([MODEL], tmp_path)
    wider = replace(MODEL, schema_version=4)
    other = replace(MODEL, name="names")
    (tmp_path / "tables" / "market.left.json").write_text("{}", encoding="utf-8")

    assert contracts.drift([wider, other], tmp_path) == [
        "market.names.json is missing",
        "market.prices.json is not what the project declares",
        "market.left.json is the schema of no table",
    ]
