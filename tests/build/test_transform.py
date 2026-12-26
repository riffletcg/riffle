"""The dbt project as it is declared.

Each staging model has a feed and shape, and each table a contract and tests.
"""

import json

import pytest

from riffle import build, curation
from riffle.build import project
from tests.build.support import golden

STAGING = project.TRANSFORM / "models" / "staging"


@pytest.fixture(scope="module")
def declared():
    """What dbt kept of the golden build's project: every model, source, and test."""
    kept = json.loads(
        (golden()[1].path / "dbt" / "manifest.json").read_text(encoding="utf-8")
    )
    return kept["nodes"], kept["sources"]


def models(nodes: dict) -> dict:
    return {
        key: node for key, node in nodes.items() if node["resource_type"] == "model"
    }


def gates(nodes: dict) -> dict[str, set[str]]:
    """Return the gates the tests of each model belong to, by the model's name."""
    named = {key: node["name"] for key, node in models(nodes).items()}
    found: dict[str, set[str]] = {name: set() for name in named.values()}
    for node in nodes.values():
        if node["resource_type"] == "test":
            for read in node["depends_on"]["nodes"]:
                if read in named:
                    found[named[read]].add(node["config"]["meta"]["gate"])
    return found


def test_there_is_one_staging_model_for_each_feed_and_version_of_its_shape(declared):
    nodes, sources = declared
    feeds = {
        f"stg_{source['source_name']}__{source['name']}": key
        for key, source in sources.items()
        if "feed" in source["meta"]
    }
    staging = {
        node["name"]: node
        for node in models(nodes).values()
        if node["name"].startswith("stg_")
    }

    assert sorted(staging) == sorted(feeds)
    for name, node in staging.items():
        assert node["depends_on"]["nodes"] == [feeds[name]], name
        assert node["config"]["materialized"] == "view", name


def test_a_staging_model_is_filed_under_its_source_and_named_for_its_feed_and_version(
    declared,
):
    _nodes, sources = declared

    found = sorted(
        str(path.relative_to(STAGING)) for path in STAGING.rglob("stg_*.sql")
    )

    assert found == [
        "cardkingdom/stg_cardkingdom__pricelist__v1.sql",
        "cardmarket/stg_cardmarket__price_guide__v1.sql",
        "cardmarket/stg_cardmarket__products__v1.sql",
        "consented/stg_consented__lists__v1.sql",
        "consented/stg_consented__match_results__v1.sql",
        "fabcube/stg_fabcube__cards__v1.sql",
        "fabcube/stg_fabcube__sets__v1.sql",
        "goatbots/stg_goatbots__cards__v1.sql",
        "goatbots/stg_goatbots__prices__v1.sql",
        "legendstory/stg_legendstory__documents__v1.sql",
        "legion/stg_legion__kits__v1.sql",
        "legion/stg_legion__points__v1.sql",
        "legion/stg_legion__units__v1.sql",
        "legion/stg_legion__upgrades__v1.sql",
        "lists/stg_lists__files__v1.sql",
        "manabox/stg_manabox__collection__v1.sql",
        "manapool/stg_manapool__singles__v1.sql",
        "mtgjson/stg_mtgjson__prices__v1.sql",
        "mtgjson/stg_mtgjson__sets__v1.sql",
        "mtgo/stg_mtgo__events__v1.sql",
        "scryfall/stg_scryfall__cards__v1.sql",
        "scryfall/stg_scryfall__migrations__v1.sql",
        "scryfall/stg_scryfall__rulings__v1.sql",
        "scryfall/stg_scryfall__sets__v1.sql",
        "tcgcsv/stg_tcgcsv__prices__v1.sql",
        "tcgcsv/stg_tcgcsv__products__v1.sql",
        "wizards/stg_wizards__documents__v1.sql",
    ]
    for source in sources.values():
        if "feed" in source["meta"]:
            assert source["name"].endswith(f"__v{source['meta']['version']}"), source[
                "name"
            ]


def test_each_feed_a_staging_model_reads_is_a_defined_sources_or_an_owners_file(
    declared,
):
    nodes, _sources = declared
    defined = set(curation.sources())
    owned = {
        node["name"] for node in models(nodes).values() if "private" in node["tags"]
    }

    for feed in build.declared().feeds:
        assert feed.source in defined or f"stg_{feed.source}__{feed.table}" in owned, (
            feed.table
        )


def test_every_staging_model_checks_that_the_values_it_needs_are_there(declared):
    nodes, _sources = declared

    for name, found in gates(nodes).items():
        if name.startswith("stg_"):
            assert "required_values_missing" in found, name


def test_every_released_table_has_an_enforced_contract_with_a_type_for_each_column(
    declared,
):
    nodes, _sources = declared
    kept = [
        node for node in models(nodes).values() if node["config"]["meta"].get("dataset")
    ]

    assert (
        len(
            [
                node
                for node in kept
                if node["config"]["meta"]["dataset"] != build.PRIVATE
            ]
        )
        == 80
    )
    for node in kept:
        assert node["config"]["contract"]["enforced"] is True, node["name"]
        assert node["config"]["materialized"] == "table", node["name"]
        assert node["columns"], node["name"]
        for column in node["columns"].values():
            assert column["data_type"], (node["name"], column["name"])
            assert column["meta"]["origin"], (node["name"], column["name"])


def test_each_released_table_is_tested_for_a_row_a_key_and_rows_lost_since_last_build(
    declared,
):
    nodes, _sources = declared
    found = gates(nodes)

    for model in build.declared().released():
        assert "duplicate_keys" in found[model.name], model.name
        assert any(gate.endswith("_rows_lost") for gate in found[model.name]), (
            model.name
        )


def test_every_gate_a_test_names_is_one_curation_sets_a_level_for(declared):
    nodes, _sources = declared
    known = curation.quality().gates

    named = {
        node["config"]["meta"]["gate"]
        for node in nodes.values()
        if node["resource_type"] == "test"
    }

    assert named <= set(known)
    assert {known[gate].level for gate in named} == {"hold", "warn"}


def test_a_models_game_and_capability_are_ones_the_games_file_declares(declared):
    games = curation.games()

    tagged = [model for model in build.declared().models if model.game]

    assert tagged != []
    for model in tagged:
        assert model.capability in games[model.game].capabilities, model.name
