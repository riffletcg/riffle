"""Flesh and Blood's catalog, built from two days of the card data set.

The tests cover its hard cards and seed checks.
"""

import shutil
import uuid
from datetime import timedelta
from functools import cache
from pathlib import Path

import duckdb
import pytest
import riffle_core

from riffle import build
from riffle.build import Build, identity, project, search
from tests.build import catalog, fab
from tests.build.fab import FIRST, HERO, SECOND, TRIPLET
from tests.build.support import copied
from tests.providers.support import NOW

GAME = "fab"


@cache
def built() -> tuple[Path, Build]:
    """Build the two days' store once a test run; tests read it and change nothing."""
    root = copied(fab.STORE, "riffle-fab-")
    return root, build.build(root=root, clock=lambda: NOW)


def rows(table: str, **having) -> list[dict]:
    """Read the game's rows of a two-day build's table that have the values given."""
    root, made = built()
    held = build.read(made.id, "catalog", table, root=root).to_pylist()
    return [
        row
        for row in held
        if row.get("game_id", GAME) == GAME
        and all(row[k] == v for k, v in having.items())
    ]


def card(name: str, pitch: int | None = None) -> str:
    return identity.derive(
        "fab_card", f"{riffle_core.seed_name(name).text}:{pitch or 'none'}"
    )


def product(printed: str, edition: str, art: str = "none") -> str:
    return identity.derive("fab_printing", f"{printed}:{edition}:{art}")


def found(made: Build, gate: str) -> list[str]:
    return [each.test for each in made.quality["catalog"].findings if each.gate == gate]


def test_each_seed_form_gives_its_pinned_id():
    assert (
        identity.derive("fab_card", "ember strike:1")
        == "e3de7b5c-0554-51e0-a75b-2ab4fe33330e"
    )
    assert identity.derive("fab_printing", "TST001:alpha:none") == product(
        "TST001", "alpha"
    )
    assert (
        identity.derive("fab_printing", "WTR001:alpha:none")
        == "912f72af-a67e-5645-b518-7062d67e761e"
    )
    assert identity.derive("fab_set", "WTR") == "edc680d7-e9fe-5799-a345-82906ff47724"
    assert (
        identity.derive("fab_illustration", "WTR001:none")
        == "5b53867b-c0b7-5e0e-99b3-4d3a715800e7"
    )


@pytest.mark.parametrize(
    "name",
    [
        "Ember Strike",
        "Snatch-'n-Grab",
        "  Aria,   Edge of Dawn ",
        "R.O.C.K.",
        "Æther Ward",
        "Fóla's Call",
        "Tear!",
    ],
)
def test_the_build_normalises_a_printed_name_for_a_seed_as_the_core_does(name):
    database = duckdb.connect()
    identity.register(database)

    said, doubtful = database.execute(
        "select seed_name(?), seed_name_doubtful(?)", [name, name]
    ).fetchone()

    assert said == riffle_core.seed_name(name).text
    assert not doubtful


@pytest.mark.parametrize("name", ["Straße", "ﬁnal Blow", "Ｗide Swing"])  # noqa: RUF001
def test_a_name_the_build_would_normalise_otherwise_than_the_core_is_marked_doubtful(
    name,
):
    database = duckdb.connect()
    identity.register(database)

    assert database.execute("select seed_name_doubtful(?)", [name]).fetchone()[0]


def test_the_three_cards_of_a_pitch_triplet_are_three_items_of_one_name():
    triplet = {row["item_id"] for row in rows("items", name=TRIPLET)}

    assert triplet == {card(TRIPLET, pitch) for pitch in (1, 2, 3)}
    assert sorted(
        row["pitch"] for row in rows("fab_cards") if row["item_id"] in triplet
    ) == [1, 2, 3]


def test_one_card_id_in_alpha_and_unlimited_is_two_printings_with_one_piece_of_art():
    printed = {
        row["product_id"]: row for row in rows("printings", collector_number="TST001")
    }
    alpha, unlimited = (
        printed[product("TST001", "alpha")],
        printed[product("TST001", "unlimited")],
    )

    assert len(printed) == 2
    assert alpha["illustration_id"] == unlimited["illustration_id"]
    assert alpha["finishes"] == ["nonfoil"]
    assert unlimited["finishes"] == ["nonfoil", "rainbow_foil"]
    assert {
        row["edition"] for row in rows("fab_printings") if row["product_id"] in printed
    } == {
        "alpha",
        "unlimited",
    }
    (art,) = rows("illustrations", illustration_id=alpha["illustration_id"])
    assert art["first_product_id"] == product("TST001", "alpha")


def test_each_art_variation_of_a_card_is_a_printing_with_its_own_art_and_finish():
    wing = rows("printings", collector_number="TST020")

    assert sorted(row["product_id"] for row in wing) == sorted(
        product("TST020", "first", art)
        for art in ("none", "extended_art", "alternate_art", "full_art")
    )
    assert len({row["illustration_id"] for row in wing}) == 4
    (cold,) = (
        row
        for row in wing
        if row["product_id"] == product("TST020", "first", "alternate_art")
    )
    assert cold["finishes"] == ["cold_foil"]
    assert cold["rarity"] == "majestic"


def test_a_printing_added_on_the_second_day_is_seen_from_then():
    (added,) = rows("products", product_id=product("TST020", "first", "full_art"))

    assert added["first_seen"].replace(tzinfo=None) == SECOND.replace(tzinfo=None)


def test_a_token_is_an_item_no_list_is_built_from():
    (spark,) = rows("items", name="Spark")

    assert spark["component"] == "token"
    assert spark["collectible"] is False


def test_a_hero_has_its_class_talent_life_and_intellect_and_no_pitch():
    (hero,) = rows("fab_cards", item_id=card(HERO))

    assert hero["classes"] == ["warrior"]
    assert hero["talents"] == ["light"]
    assert hero["card_types"] == ["hero"]
    assert (hero["life"], hero["intellect"], hero["pitch"]) == ("40", "4", None)


def searched(query: str) -> set[str]:
    """Return the items a search of the search dataset matches, as a device runs it."""
    root, made = built()
    dataset = search.dataset(made.id, GAME, root=root)
    matched = riffle_core.search(GAME, query, dataset.rows, None)
    assert matched.errors == []
    by_product = {each.product_id: each.item_id for each in dataset.products}
    return {by_product[each] for each in matched.ids}


def test_a_search_finds_a_card_by_its_pitch_class_and_talent():
    assert searched(f'"{TRIPLET}" pitch:2') == {card(TRIPLET, 2)}
    assert searched("class:warrior talent:light t:hero") == {card(HERO)}
    assert searched("class:wizard") == set()


def test_every_name_of_a_card_with_a_pitch_carries_its_colour_as_a_qualifier():
    root, made = built()
    names = [
        row
        for row in build.read(made.id, "search", "search_names", root=root).to_pylist()
        if row["game_id"] == GAME
    ]
    dataset = search.dataset(made.id, GAME, root=root)

    assert {
        row["qualifier"] for row in names if row["item_id"] == card(TRIPLET, 3)
    } == {"blue"}
    assert {row["qualifier"] for row in names if row["item_id"] == card(HERO)} == {None}
    assert {
        (each.name, each.qualifier)
        for each in dataset.names
        if each.item_id == card(TRIPLET, 1)
    } >= {(TRIPLET, "red")}


def test_a_printing_in_the_search_dataset_leaves_magics_frame_border_and_promo_empty():
    root, made = built()
    printed = [
        row
        for row in build.read(
            made.id, "search", "search_printings", root=root
        ).to_pylist()
        if row["game_id"] == GAME
    ]

    assert printed
    assert {(row["frame"], row["border"], row["promo"]) for row in printed} == {
        (None, None, None)
    }


def test_a_printing_from_the_search_dataset_in_collection_csv_is_read_and_matched():
    root, made = built()
    items = {
        row["item_id"]: row
        for row in build.read(made.id, "search", "search_items", root=root).to_pylist()
    }
    printed = [
        row
        for row in build.read(
            made.id, "search", "search_printings", root=root
        ).to_pylist()
        if row["game_id"] == GAME
    ]
    saved = "2026-12-01T06:00:00Z"
    lots = [
        riffle_core.Lot(
            id=str(uuid.uuid4()),
            holding=riffle_core.Holding(
                printing=riffle_core.Printing(
                    game=GAME,
                    card_id=row["card_id"],
                    name=items[row["item_id"]]["name"],
                    set_code=row["set"],
                    edition=row["edition"],
                    collector_number=row["number"],
                    art_variation=row["art_variation"],
                    pitch=items[row["item_id"]]["pitch"],
                    language=row["lang"],
                ),
                finish="normal",
                condition=None,
            ),
            quantity=1,
            first_saved=saved,
            last_changed=saved,
            newest_scan=None,
        )
        for row in printed
    ]
    dataset = search.dataset(made.id, GAME, root=root)

    read = riffle_core.read_collection(riffle_core.collection_csv(lots).text, None)
    matched = riffle_core.match_collection(
        read, GAME, dataset.names, dataset.products, None
    )

    assert read.problems == []
    assert [
        (
            each.holding.printing.card_id,
            each.holding.printing.edition,
            each.holding.printing.art_variation,
        )
        for each in read.rows
    ] == [(row["card_id"], row["edition"], row["art_variation"]) for row in printed]
    assert ("TST020", "first", "extended_art") in {
        (row["card_id"], row["edition"], row["art_variation"]) for row in printed
    }
    assert [each.item_id for each in matched.entries] == [
        row["item_id"] for row in printed
    ]
    assert [each.product_id for each in matched.entries] == [
        row["product_id"] for row in printed
    ]


def test_equipment_and_a_weapon_have_no_pitch_and_their_subtypes():
    (saber,) = rows("fab_cards", item_id=card("Steel Saber"))

    assert saber["card_types"] == ["weapon"]
    assert saber["subtypes"] == ["sword", "1h"]
    assert saber["pitch"] is None


def test_a_card_banned_in_classic_constructed_is_banned_there_and_legal_elsewhere():
    statuses = {
        row["format"]: row["status"]
        for row in rows("legalities", item_id=card("Overreach", 3))
    }

    assert statuses == {
        "cc": "banned",
        "blitz": "legal",
        "commoner": "legal",
        "ll": "legal",
    }


def test_a_hero_who_becomes_a_living_legend_is_no_longer_legal_from_that_day():
    (now,) = rows("legalities", item_id=card(HERO), format="cc")
    history = sorted(
        rows("legality_history", item_id=card(HERO), format="cc"),
        key=lambda row: row["valid_from"],
    )

    assert now["status"] == "not_legal"
    assert [(row["status"], row["valid_from"], row["valid_to"]) for row in history] == [
        ("legal", FIRST.date(), SECOND.date()),
        ("not_legal", SECOND.date(), None),
    ]


def test_every_seed_is_kept_as_an_external_id_beside_the_data_sets_own_ids():
    known = {
        (row["source"], row["external_id"]): row["riffle_id"]
        for row in rows("external_ids")
    }

    assert known[("fab_card", "ember strike:1")] == card(TRIPLET, 1)
    assert known[("fabcube", "c-ember-red")] == card(TRIPLET, 1)
    assert known[("fab_printing", "TST001:unlimited:none")] == product(
        "TST001", "unlimited"
    )
    assert known[("fabcube_printing", "p-TST001-U-R")] == product("TST001", "unlimited")
    assert known[("fab_set", "TST")] == identity.derive("fab_set", "TST")


def test_the_two_days_pass_every_seed_check():
    _root, made = built()

    assert found(made, "seeds_in_doubt") == []
    assert {each.gate for each in made.quality["catalog"].findings} == {
        "known_items_wrong"
    }, "only Magic's known items, which this store does not hold, are missing"


def broken(cards: list[dict]) -> Build:
    """Build a store whose second day's card file holds the cards given."""
    root = copied(fab.STORE, "riffle-fab-broken-")
    shutil.rmtree(root / "captures")
    second = (
        "fabcube",
        "card/english",
        f"{fab.BASE}/card.json",
        fab.body(cards),
        SECOND,
    )
    catalog.store(root, [*fab.captures()[:2], second])
    return build.build(root=root, clock=lambda: NOW + timedelta(hours=1))


@pytest.fixture(scope="module")
def doubtful() -> Build:
    """A second day with two cards of one name and pitch.

    It also has an unknown code and a name not normalised.
    """
    cards = fab.cards(SECOND)
    cards[5] |= {"name": "Overreach", "pitch": "3", "types": ["Generic", "Instant"]}
    cards[6]["printings"] = [fab.printing("TST040", "Z")]
    cards[7]["name"] = "Plated Gauntleſ"  # noqa: RUF001
    return broken(cards)


def test_two_cards_of_one_name_and_pitch_hold_the_catalog_before_an_id_is_minted(
    doubtful,
):
    assert "fab_card_seed_shared" in found(doubtful, "seeds_in_doubt")
    assert "catalog" in doubtful.held


def test_an_edition_the_vocabulary_does_not_know_holds_the_catalog(doubtful):
    assert "fab_code_unknown" in found(doubtful, "seeds_in_doubt")


def test_a_name_the_build_cannot_normalise_as_the_core_does_holds_the_catalog(doubtful):
    assert "fab_name_doubtful" in found(doubtful, "seeds_in_doubt")


def test_the_seed_checks_are_tests_of_the_identity_capability_of_the_game():
    tests = project.TRANSFORM / "tests" / "games" / "fab"

    for path in sorted(tests.glob("*.sql")):
        text = path.read_text(encoding="utf-8")
        assert "'gate': 'seeds_in_doubt'" in text, path.name
        assert "tags=['game:fab', 'capability:identity']" in text, path.name
