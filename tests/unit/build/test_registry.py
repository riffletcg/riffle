"""The registry: each game's capabilities, and which models a build runs for it."""

import pytest

from riffle import build
from riffle.build import registry
from riffle.build.project import Model
from riffle.curation import Game

MAGIC = Game(
    "mtg",
    "Magic: The Gathering",
    ("card",),
    ("paper",),
    ("nonfoil",),
    ("identity", "parts"),
)
FLESH = Game(
    "fab", "Flesh and Blood", ("card",), ("paper",), ("nonfoil",), ("identity",)
)
GAMES = registry.Registry({"mtg": MAGIC, "fab": FLESH})


def model(name: str, game: str = "", capability: str = "") -> Model:
    return Model(name, f"model.riffle.{name}", game, capability, "", (), 1, ())


MODELS = (
    model("items"),
    model("mtg__items", "mtg", "identity"),
    model("fab__items", "fab", "identity"),
    model("mtg__faces", "mtg", "parts"),
    model("fab__faces", "fab", "parts"),
    model("int_mtg__cards", "mtg", "identity"),
)


def test_a_game_that_declares_a_capability_is_given_its_models():
    assert GAMES.require("mtg", "parts") is MAGIC
    assert [each.name for each in GAMES.models("mtg", "identity", MODELS)] == [
        "mtg__items",
        "int_mtg__cards",
    ]


def test_an_undeclared_capability_is_refused_by_name():
    with pytest.raises(build.Undeclared) as refused:
        GAMES.models("fab", "parts", MODELS)

    assert (
        str(refused.value)
        == "Flesh and Blood (fab) does not declare the capability parts"
    )


def test_an_undeclared_game_is_refused_by_name():
    with pytest.raises(build.Undeclared) as refused:
        GAMES.require("swl", "identity")

    assert str(refused.value) == "no curation file declares the game swl"


def test_a_build_leaves_out_the_models_of_a_capability_a_game_does_not_declare():
    chosen = GAMES.selected(MODELS)

    assert chosen.left_out == ("fab__faces",)
    assert chosen.providers == {"items": ("fab", "mtg"), "faces": ("mtg",)}


def test_a_model_of_an_unknown_game_or_of_no_capability_the_build_has_is_refused():
    with pytest.raises(
        build.Undeclared, match="no curation file declares the game swl"
    ):
        GAMES.selected([model("swl__units", "swl", "identity")])
    with pytest.raises(build.Undeclared) as refused:
        GAMES.selected([model("mtg__decks", "mtg", "legality")])

    assert str(refused.value) == (
        "the model mtg__decks is tagged for the capability legality, "
        "and the build has identity, parts, variants, boosters, rules"
    )


def test_the_checkouts_games_declare_what_the_projects_models_are_tagged_for():
    chosen = registry.read().selected(build.declared().models)

    assert chosen.left_out == ()
    assert set(chosen.providers["items"]) == {"mtg", "fab", "swl"}
    assert {"identity", "parts", "variants", "boosters"} <= set(
        registry.read().game("mtg").capabilities
    )
