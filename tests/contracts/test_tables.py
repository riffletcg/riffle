"""Each released table against its schema, and the schemas against the dbt project."""

import json

import pyarrow.parquet as pq
import pytest

from riffle import build
from riffle.build import contracts
from riffle.common import files
from tests.build.support import golden

RELEASED = {model.name: model for model in build.declared().released()}


def test_the_schema_files_are_the_ones_the_dbt_contracts_generate():
    assert contracts.drift(tuple(RELEASED.values())) == []


def test_there_is_one_schema_file_for_each_released_table_and_no_other():
    kept = sorted(
        path.name for path in (files.CONTRACTS / contracts.TABLES).glob("*.json")
    )

    assert kept == sorted(
        f"{model.dataset}.{name}.json" for name, model in RELEASED.items()
    )
    assert len(kept) == 80


def test_a_contract_that_changes_without_its_schema_file_is_drift(tmp_path):
    contracts.write(tuple(RELEASED.values()), tmp_path)
    path = contracts.path(RELEASED["items"], tmp_path)
    said = json.loads(path.read_text(encoding="utf-8"))
    said["fields"][0]["nullable"] = True
    files.write_json(path, said)

    assert contracts.drift(tuple(RELEASED.values()), tmp_path) == [
        "catalog.items.json is not what the project declares"
    ]


@pytest.mark.parametrize("table", sorted(RELEASED))
def test_a_built_table_has_the_schema_its_file_gives(table):
    root, made = golden()
    model = RELEASED[table]

    written = pq.read_schema(build.where(made.id, model.dataset, table, root=root))

    # Compared as the file writes it: a map read back from Parquet names its entries
    # after the column, which the file's form does not keep.
    assert contracts.document(written) == json.loads(
        contracts.path(model).read_text(encoding="utf-8")
    )


@pytest.mark.parametrize("table", sorted(RELEASED))
def test_a_built_table_has_no_empty_required_value_and_no_two_rows_of_one_key(
    table,
):
    root, made = golden()
    model = RELEASED[table]

    held = build.read(made.id, model.dataset, table, root=root)

    for column in model.columns:
        if column.required:
            assert held.column(column.name).null_count == 0, column.name
    keys = held.select(list(model.key)).to_pylist()
    assert (
        len({json.dumps(key, sort_keys=True, default=str) for key in keys})
        == held.num_rows
    )


def test_every_schema_file_names_its_table_its_key_and_whose_value_each_column_is():
    filled = {table.table: table.rows for table in golden()[1].tables}

    for name, model in RELEASED.items():
        said = json.loads(contracts.path(model).read_text(encoding="utf-8"))
        about = {each["key"]: each["value"] for each in said["metadata"]}

        assert (about["dataset"], about["table"]) == (model.dataset, name)
        assert json.loads(about["key"]) == list(model.key) != []
        # A table no game fills yet is at version 0: its shape is declared and not yet
        # promised.
        assert int(about["schema_version"]) >= (1 if filled[name] else 0)
        for field in said["fields"]:
            assert "origin" in {each["key"] for each in field["metadata"]}, (
                name,
                field["name"],
            )
