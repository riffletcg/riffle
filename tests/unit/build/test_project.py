"""What a dbt project declares, read through dbt.

That is its feeds, its models, and what each test guards.
"""

import pytest

from riffle import build
from riffle.build import driver, project


@pytest.fixture
def declared(small):
    return driver.declared()


def test_a_feed_is_a_source_that_says_which_captures_it_reads_newest_shape_first(
    declared,
):
    first, second = declared.feeds

    assert (first.source, first.table, first.version) == ("example", "prices__v2", 2)
    assert (second.table, second.version, second.rows) == (
        "prices__v1",
        1,
        "$.prices[*]",
    )
    assert first.covers("example", "prices")
    assert not first.covers("example", "prices/2") and not first.covers(
        "other", "prices"
    )
    assert [
        (column.name, column.type, column.required) for column in first.columns
    ] == [
        ("name", "varchar", True),
        ("cents", "bigint", True),
    ]


def test_a_released_table_has_a_dataset_a_key_a_version_and_its_columns(declared):
    names, prices = declared.released()

    assert (names.name, names.dataset, names.key, names.schema_version) == (
        "names",
        "catalog",
        ("name",),
        1,
    )
    assert (prices.name, prices.dataset, prices.schema_version) == (
        "prices",
        "market",
        2,
    )
    assert names.description == "Each name a capture has priced."
    name, first_seen = names.columns
    assert (name.type, name.required, name.origin) == ("varchar", True, "example")
    assert name.description == "The name, as the list gives it."
    assert (first_seen.type, first_seen.required, first_seen.origin) == (
        "timestamp",
        True,
        "riffle",
    )
    assert [column.required for column in prices.columns] == [True, False, True, True]


def test_a_model_with_no_dataset_is_not_released_and_one_left_out_is_not_either(
    declared,
):
    assert [model.name for model in declared.models] == [
        "matching",
        "names",
        "observed",
        "prices",
    ]
    assert [model.name for model in declared.released(["names"])] == ["prices"]


def test_a_test_belongs_to_a_gate_and_guards_the_datasets_its_table_reaches(declared):
    found = {check.name: check for check in declared.checks.values()}

    assert found["not_negative_prices_cents"].gate == "values_out_of_domain"
    assert found["not_negative_prices_cents"].datasets == ("market",)
    assert found["modest_prices_cents"].gate == "match_rate_fell"


def test_the_packages_own_project_tags_every_game_model_and_gives_every_test_a_gate():
    declared = build.declared()

    assert all(model.capability for model in declared.models if model.game)
    between = [model for model in declared.models if model.name.startswith("int_")]
    assert {model.game for model in between if model.game} == {"mtg", "fab", "swl"}
    assert {model.name.split("__")[0] for model in between if not model.game} == {
        "int_market",
        "int_metagame",
        "int_private",
        "int_rules",
        "int_search",
    }
    assert all(check.gate for check in declared.checks.values())
    assert all(model.key and model.schema_version >= 0 for model in declared.released())


def test_a_model_that_reports_on_a_dataset_has_its_tests_guard_it():
    found = {check.name: check for check in build.declared().checks.values()}

    assert found["match_rate_fell"].datasets == ("catalog",)


def test_a_command_dbt_cannot_run_fails_with_what_dbt_said(tmp_path, monkeypatch):
    monkeypatch.setattr(project, "TRANSFORM", tmp_path / "no-project")

    with pytest.raises(build.Failed, match="dbt could not parse the transformation"):
        project.read(tmp_path / "scratch")
