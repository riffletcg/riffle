"""The checkout's curation folder: every file loads, and the files agree."""

from pathlib import Path

import pytest

from riffle import curation
from riffle.curation.reading import ROOT

# Each source's definition has its own tests, with the package that reads what it holds.
FILES = sorted(
    path
    for path in ROOT.rglob("*.toml")
    if path.relative_to(ROOT).parts[0] != "sources"
)
PER_GAME = ("formats", "legality", "tags", "archetypes", "living_legend")


def load(path: Path) -> object:
    """Read one file through the reader for its place in the folder."""
    match path.relative_to(ROOT).with_suffix("").parts:
        case ("games", code):
            return curation.games()[code]
        case ("formats", game, name):
            return curation.formats(game)[name]
        case ("legality", game):
            return curation.legality(game)
        case ("tags", game):
            return curation.tags(game)
        case ("archetypes", game):
            return curation.archetypes(game)
        case ("living_legend", game):
            return curation.living_legend(game)
        case ("aliases", scheme):
            return curation.aliases(scheme)
        case ("corrections", table):
            return curation.corrections(table)
        case ("exclusions", source):
            return curation.exclusions(source)
        case ("datasets", dataset):
            return curation.datasets()[dataset]
        case ("currencies",):
            return curation.currencies()
        case ("vendors",):
            return curation.vendors()
        case ("conditions",):
            return curation.conditions()
        case ("quality",):
            return curation.quality()
    pytest.fail(f"{path} is in no place a reader reads")


@pytest.mark.parametrize("path", FILES, ids=lambda path: str(path.relative_to(ROOT)))
def test_every_file_loads_through_its_reader(path):
    load(path)


def test_the_folder_holds_the_games_and_the_single_files():
    assert {"mtg", "fab"} <= set(curation.games())
    assert curation.currencies() and curation.vendors() and curation.quality().gates


def test_every_file_starts_with_a_comment_saying_what_it_is():
    assert [
        path for path in FILES if not path.read_text(encoding="utf-8").startswith("# ")
    ] == []


def test_every_per_game_file_is_for_a_game_the_folder_declares():
    games = set(curation.games())
    named = {
        path.relative_to(ROOT).parts[1].removesuffix(".toml")
        for kind in PER_GAME
        for path in ROOT.glob(f"{kind}/*")
    }
    assert named <= games


def test_every_alias_file_is_named_for_a_scheme_a_game_seeds_from():
    schemes = {
        scheme for game in curation.games().values() for scheme in game.seeds.values()
    }
    assert {path.stem for path in ROOT.glob("aliases/*.toml")} <= schemes


def test_every_currency_and_vendor_names_things_the_folder_declares():
    games = curation.games()
    currencies = curation.currencies()
    markets = {market for game in games.values() for market in game.markets}
    assert {currency.game for currency in currencies.values()} - {None} <= set(games)
    for vendor in curation.vendors().values():
        assert vendor.currency in currencies, vendor.code
        assert vendor.market in markets, vendor.code


def test_every_source_s_games_are_games_the_folder_declares():
    games = set(curation.games())
    for name, table in curation.sources().items():
        assert set(table.get("games", ())) <= games, name


def test_magic_s_formats_keep_the_deck_rules_the_game_plays_by():
    formats = curation.formats("mtg")
    modern, commander = formats["modern"], formats["commander"]
    assert modern.sections == (
        curation.Section("main", min=60),
        curation.Section("sideboard", max=15),
    )
    assert [(limit.limit, limit.max) for limit in modern.limits] == [
        ("copies", 4),
        ("copies", 7),
        ("copies", 9),
    ]
    assert commander.limits[0] == curation.Limit("count", min=100, max=100)
    assert commander.limits[1].max == 1
    assert [requirement.rule for requirement in commander.requires] == ["identity"]
    assert all(
        found.banned == found.restricted == "legalities" for found in formats.values()
    )


def test_a_shared_cell_needs_several_contributors_and_no_one_holding_most_of_it():
    quality = curation.quality()
    assert quality.min_contributors > 1
    assert 0 < quality.max_share < 1
