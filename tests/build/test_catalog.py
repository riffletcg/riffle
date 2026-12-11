"""Magic's catalog, built from the two days' captures.

It covers what each hard card becomes, and how an id lasts.
"""

import json
import shutil
from datetime import UTC, date, datetime, timedelta

import pytest

from riffle import build, curation
from riffle.build import identity
from riffle.captures import reading
from riffle.common import times
from tests.build import catalog
from tests.build.catalog import FIRST, SECOND, uid
from tests.build.support import copied, golden, item, one, printing, rows, scratch
from tests.providers.support import NOW

MAGIC = "mtg"
VALKI = "Valki, God of Lies // Tibalt, Cosmic Impostor"
SHAMAN = identity.derive("scryfall_oracle", uid("oracle/goblin shaman"))
PACK = identity.derive("mtgjson_sealed", catalog.PACK)
ANNOUNCED = "https://magic.example/announcements/2026-11-24"


def set_of(code: str) -> str:
    return identity.derive("scryfall_set", catalog.set_id(code))


def names(found: list[dict]) -> list[str]:
    return sorted(row["name"] for row in found)


@pytest.fixture(scope="module")
def two_days():
    """The catalog built from both days' captures."""
    return golden()[0]


@pytest.fixture(scope="module")
def first_day():
    """The catalog a first-day build made, before the second day's captures existed."""
    root = copied(catalog.STORE)
    build.build(
        root=root,
        until=SECOND.replace(hour=0, minute=0),
        clock=lambda: FIRST + timedelta(hours=2),
    )
    return root


@pytest.fixture(scope="module")
def decided():
    """A later build of both days.

    Before it, a person recorded a merge, an announcement, and whose id one is.
    """
    curated = scratch("riffle-curated-") / "curation"
    shutil.copytree(curation.reading.ROOT, curated)
    with (curated / "aliases" / "scryfall_oracle.toml").open(
        "a", encoding="utf-8"
    ) as f:
        f.write(
            f'\n[merges]\n"{uid("oracle/goblin shaman")}" = "{uid("oracle/Goblin")}"\n'
        )
    (curated / "legality").mkdir()
    (curated / "legality" / "mtg.toml").write_text(
        "version = 1\n[[changes]]\n"
        f'format = "modern"\nid = "{uid("oracle/Lightning Bolt")}"\nstatus = "banned"\n'
        f'announced = 2026-11-24\neffective = 2026-12-05\nurl = "{ANNOUNCED}"\n',
        encoding="utf-8",
    )
    (curated / "corrections").mkdir()
    (curated / "corrections" / "external_ids.toml").write_text(
        "version = 1\n[[corrections]]\n"
        'source = "arena"\nexternal_id = "70001"\nseed = '
        f'"scryfall:{uid("printing/bolt/tst")}"\n'
        'reason = "The promo is the same card on Arena."\ndate = 2026-12-02\n',
        encoding="utf-8",
    )
    root = copied(golden()[0])
    return root, build.build(
        root=root, curated=curated, clock=lambda: NOW + timedelta(days=3)
    )


@pytest.fixture(scope="module")
def troubled():
    """A later build that lost the second day's file and lacks an item it must hold."""
    root, first = golden()
    newest = [
        each
        for each in reading.captures("scryfall", root=root)
        if each.feed == "bulk/default_cards"
    ][-1]
    curated = scratch("riffle-troubled-") / "curation"
    shutil.copytree(curation.reading.ROOT, curated)
    (curated / "exclusions").mkdir()
    (curated / "exclusions" / "scryfall.toml").write_text(
        "version = 1\n[[exclusions]]\n"
        f'feed = "{newest.feed}"\nstamp = "{times.stamp(newest.stamp)}"\nsha256 '
        f'= "{newest.sha256}"\n'
        'reason = "Half the file was missing."\ndate = 2026-12-02\n',
        encoding="utf-8",
    )
    with (curated / "quality.toml").open("a", encoding="utf-8") as f:
        f.write(
            '\n[[known]]\ngame = "mtg"\nname = "Storm Crow"\nset = "tst"\nnumber = '
            '"99"\n'
        )
    held = copied(root)
    return (
        held,
        first,
        build.build(root=held, curated=curated, clock=lambda: NOW + timedelta(hours=1)),
    )


# What an id is, and how it lasts.


def test_ids_are_derived_from_the_creating_sources_ids(two_days):
    assert (
        one(two_days, "items", name="Sol Ring")["item_id"]
        == "268a79bb-a878-5926-8b86-3af97d552149"
    )
    alpha = one(two_days, "sets", code="lea")
    assert alpha["set_id"] == "3312c949-9a17-5299-b809-6eea1f1a49fb"
    ring = one(two_days, "printings", product_id="be90543e-dbd2-5a2f-aa0d-6bfabf0eb6c5")
    assert (ring["item_id"], ring["collector_number"]) == (
        "268a79bb-a878-5926-8b86-3af97d552149",
        "269",
    )
    assert (
        one(two_days, "products", product_id=ring["product_id"])["set_id"]
        == alpha["set_id"]
    )


def test_every_id_in_the_catalog_is_one_the_id_function_gives_for_an_external_id(
    two_days,
):
    derived = {
        (row["entity"], identity.derive(row["source"], row["external_id"]))
        for row in rows(two_days, "external_ids")
    }

    for table, entity, column in (
        ("items", "item", "item_id"),
        ("products", "product", "product_id"),
        ("sets", "set", "set_id"),
        ("illustrations", "illustration", "illustration_id"),
    ):
        for row in rows(two_days, table):
            assert (entity, row[column]) in derived, (table, row)


def test_an_item_keeps_its_id_when_its_card_is_renamed(first_day, two_days):
    before = one(first_day, "items", name="Inspiring Commander")
    after = one(two_days, "items", name="Inspiring Captain")

    assert before["item_id"] == after["item_id"] == item("crab")
    assert rows(two_days, "items", name="Inspiring Commander") == []
    assert (after["first_seen"], after["updated_at"]) == (FIRST, SECOND)
    assert (
        one(two_days, "products", product_id=printing("crab"))["name"]
        == "Inspiring Captain"
    )


def test_a_rename_is_kept_in_the_text_history_with_the_day_each_name_was_first_seen(
    two_days,
):
    was, now = sorted(
        rows(two_days, "text_history", item_id=item("crab")),
        key=lambda row: row["valid_from"],
    )

    assert (was["name"], was["valid_from"], was["valid_to"]) == (
        "Inspiring Commander",
        date(2026, 12, 1),
        date(2026, 12, 2),
    )
    assert (now["name"], now["valid_from"], now["valid_to"]) == (
        "Inspiring Captain",
        date(2026, 12, 2),
        None,
    )
    assert (was["recorded_at"], now["recorded_at"]) == (FIRST, SECOND)
    assert now["valid_from_basis"] == "observed"
    assert (
        was["rules_text"]
        == now["rules_text"]
        == "When this creature enters, draw a card."
    )


def test_a_record_folded_into_another_points_at_its_survivor_and_is_not_retired(
    first_day, two_days
):
    twin, survivor = printing("bolt/tst/twin"), printing("bolt/tst")

    assert one(first_day, "products", product_id=twin)["merged_into"] is None
    folded = one(two_days, "products", product_id=twin)
    assert (folded["merged_into"], folded["retired_at"]) == (survivor, None)
    kept = one(two_days, "products", product_id=survivor)
    assert (kept["merged_into"], kept["retired_at"], kept["first_seen"]) == (
        None,
        None,
        FIRST,
    )
    assert one(two_days, "merges", retired_id=twin) == {
        "entity": "product",
        "retired_id": twin,
        "game_id": MAGIC,
        "survivor_id": survivor,
        "source": "scryfall_migrations",
        "recorded_at": datetime(2026, 12, 2, 9, tzinfo=UTC),
        "updated_at": datetime(2026, 12, 2, 9, tzinfo=UTC),
    }


def test_a_folded_records_own_id_at_its_source_still_finds_it(two_days):
    found = one(
        two_days,
        "external_ids",
        source="scryfall",
        external_id=uid("printing/bolt/tst/twin"),
    )

    assert found["riffle_id"] == printing("bolt/tst/twin")
    assert (
        one(two_days, "external_ids", source="multiverse", external_id="800002")[
            "riffle_id"
        ]
        == found["riffle_id"]
    )


def test_a_printing_keeps_its_id_when_its_id_at_its_source_changes(first_day, two_days):
    first, second = printing("bolt/lea/first"), printing("bolt/lea/second")

    before = one(first_day, "printings", collector_number="161")
    after = one(two_days, "printings", collector_number="161")
    assert before["product_id"] == after["product_id"] == first
    assert (after["first_seen"], after["last_seen"], after["retired_at"]) == (
        FIRST,
        SECOND,
        None,
    )
    assert rows(two_days, "products", product_id=second) == []
    assert rows(two_days, "merges", retired_id=first) == []


def test_both_of_a_changed_ids_spellings_find_the_one_row(two_days):
    old = one(
        two_days,
        "external_ids",
        source="scryfall",
        external_id=uid("printing/bolt/lea/first"),
    )
    new = one(
        two_days,
        "external_ids",
        source="scryfall",
        external_id=uid("printing/bolt/lea/second"),
    )

    assert old["riffle_id"] == new["riffle_id"] == printing("bolt/lea/first")
    assert (old["retired_at"], new["retired_at"]) == (SECOND, None)
    assert (old["first_seen"], new["first_seen"]) == (FIRST, SECOND)


def test_a_record_split_in_two_keeps_its_id_and_the_new_record_gets_its_own(
    first_day, two_days
):
    assert len(rows(first_day, "items", name="Goblin")) == 1
    assert one(first_day, "printings", product_id=printing("goblin/2"))[
        "item_id"
    ] == item("Goblin")

    kept = one(two_days, "items", item_id=item("Goblin"))
    new = one(two_days, "items", item_id=SHAMAN)
    assert (kept["first_seen"], kept["retired_at"]) == (FIRST, None)
    assert (new["name"], new["first_seen"], new["merged_into"]) == (
        "Goblin",
        SECOND,
        None,
    )
    assert one(two_days, "printings", product_id=printing("goblin/1"))[
        "item_id"
    ] == item("Goblin")
    moved = one(two_days, "printings", product_id=printing("goblin/2"))
    assert (moved["item_id"], moved["first_seen"], moved["updated_at"]) == (
        SHAMAN,
        FIRST,
        SECOND,
    )


def test_a_merge_a_person_records_points_the_merged_item_at_its_survivor(decided):
    root, _made = decided

    merged = one(root, "items", item_id=SHAMAN)
    assert (merged["merged_into"], merged["retired_at"]) == (item("Goblin"), None)
    assert one(root, "items", item_id=item("Goblin"))["merged_into"] is None
    said = one(root, "merges", entity="item")
    assert (said["retired_id"], said["survivor_id"], said["source"]) == (
        SHAMAN,
        item("Goblin"),
        "curation",
    )


def test_a_printing_its_source_withdrew_is_retired_and_kept(two_days):
    gone = one(two_days, "printings", product_id=printing("bolt/tst/de"))

    assert (
        gone["lang"],
        gone["first_seen"],
        gone["last_seen"],
        gone["retired_at"],
    ) == (
        "de",
        FIRST,
        FIRST,
        SECOND,
    )
    assert gone["updated_at"] == SECOND
    assert (
        one(two_days, "products", product_id=gone["product_id"])["retired_at"] == SECOND
    )
    assert rows(two_days, "merges", retired_id=gone["product_id"]) == []


def test_a_printing_added_on_the_second_day_is_first_seen_then(first_day, two_days):
    added = printing("fire/promo")

    assert rows(first_day, "printings", product_id=added) == []
    assert one(two_days, "printings", product_id=added)["first_seen"] == SECOND


def test_a_row_no_capture_changed_says_when_it_was_last_changed(two_days):
    ring = one(two_days, "items", name="Sol Ring")

    assert (ring["first_seen"], ring["last_seen"], ring["updated_at"]) == (
        FIRST,
        SECOND,
        FIRST,
    )


# The cards that are hard to file.


def test_every_card_is_one_item_whatever_it_is_printed_on(two_days):
    cards = rows(two_days, "items", component="card", collectible=True)

    assert names(cards) == [
        "Akki Lavarunner // Tok-Tok, Volcano Born",
        "Black Lotus",
        "Bonecrusher Giant // Stomp",
        "Brainstorm",
        "Bruna, the Fading Light",
        "Counterspell",
        "Delver of Secrets // Insectile Aberration",
        "Fire // Ice",
        "Gisela, the Broken Blade",
        "Inspiring Captain",
        "Invasion of Zendikar // Awakened Skyclave",
        "Island",
        "Krenko's Command",
        "Lightning Bolt",
        "Mountain",
        "Ponder",
        "Preordain",
        "Sol Ring",
        VALKI,
        "Volcanic Island",
    ]
    assert (
        len(rows(two_days, "items"))
        == len(rows(two_days, "cards"))
        == len(rows(two_days, "mtg_cards"))
        == 25
    )


@pytest.mark.parametrize(
    ("name", "layout", "faces"),
    [
        ("Fire // Ice", "split", [("Fire", "{1}{R}"), ("Ice", "{1}{U}")]),
        (
            "Delver of Secrets // Insectile Aberration",
            "transform",
            [("Delver of Secrets", "{U}"), ("Insectile Aberration", "")],
        ),
        (
            VALKI,
            "modal_dfc",
            [
                ("Valki, God of Lies", "{1}{B}"),
                ("Tibalt, Cosmic Impostor", "{5}{B}{R}"),
            ],
        ),
        (
            "Bonecrusher Giant // Stomp",
            "adventure",
            [("Bonecrusher Giant", "{2}{R}"), ("Stomp", "{1}{R}")],
        ),
        (
            "Akki Lavarunner // Tok-Tok, Volcano Born",
            "flip",
            [("Akki Lavarunner", "{3}{R}"), ("Tok-Tok, Volcano Born", "")],
        ),
        (
            "Invasion of Zendikar // Awakened Skyclave",
            "transform",
            [("Invasion of Zendikar", "{3}{G}"), ("Awakened Skyclave", "")],
        ),
        ("Lightning Bolt", "normal", [("Lightning Bolt", "{R}")]),
    ],
)
def test_a_card_with_two_halves_or_two_sides_is_one_item_with_a_face_for_each(
    two_days, name, layout, faces
):
    found = sorted(
        rows(two_days, "faces", item_id=item(name)), key=lambda row: row["face"]
    )

    assert [(row["name"], row["cost"]) for row in found] == faces
    assert [row["face"] for row in found] == list(range(len(faces)))
    assert one(two_days, "mtg_cards", item_id=item(name))["layout"] == layout


def test_a_cards_rules_text_joins_its_faces_and_each_face_keeps_its_own(two_days):
    fire = item("Fire // Ice")

    whole = one(two_days, "cards", item_id=fire)
    assert whole["type_line"] == "Instant // Instant"
    assert whole["rules_text"] == (
        "Fire deals 2 damage divided as you choose among one or two targets.\n"
        "Tap target permanent.\nDraw a card."
    )
    assert (
        one(two_days, "faces", item_id=fire, face=1)["rules_text"]
        == "Tap target permanent.\nDraw a card."
    )
    card = one(two_days, "mtg_cards", item_id=fire)
    assert (card["mana_cost"], card["mana_value"], card["colors"]) == (
        "{1}{R} // {1}{U}",
        4.0,
        ["U", "R"],
    )


def test_what_a_face_alone_has_is_kept_with_the_face(two_days):
    tibalt = one(two_days, "faces", item_id=item(VALKI), face=1)
    battle = one(
        two_days,
        "faces",
        item_id=item("Invasion of Zendikar // Awakened Skyclave"),
        face=0,
    )
    back = one(
        two_days,
        "faces",
        item_id=item("Delver of Secrets // Insectile Aberration"),
        face=1,
    )

    assert json.loads(tibalt["extra"]) == {
        "colors": ["B", "R"],
        "color_indicator": [],
        "loyalty": "5",
    }
    assert (battle["type_line"], json.loads(battle["extra"])["defense"]) == (
        "Battle — Siege",
        "3",
    )
    assert json.loads(back["extra"]) == {
        "colors": ["U"],
        "color_indicator": ["U"],
        "power": "3",
        "toughness": "2",
    }
    valki = one(two_days, "mtg_cards", item_id=item(VALKI))
    assert (valki["colors"], valki["color_identity"]) == (["B"], ["B", "R"])


def test_the_two_halves_of_a_meld_are_cards_and_what_they_make_is_not_one_a_list_holds(
    two_days,
):
    gisela, bruna, brisela = (
        one(two_days, "items", name=name)
        for name in (
            "Gisela, the Broken Blade",
            "Bruna, the Fading Light",
            "Brisela, Voice of Nightmares",
        )
    )

    assert (gisela["collectible"], bruna["collectible"], brisela["collectible"]) == (
        True,
        True,
        False,
    )
    related = {
        (row["item_id"], row["related_id"]): row["relation"]
        for row in rows(two_days, "relations")
        if row["relation"].startswith("meld")
    }
    assert related == {
        (gisela["item_id"], brisela["item_id"]): "meld_result",
        (bruna["item_id"], brisela["item_id"]): "meld_result",
        (gisela["item_id"], bruna["item_id"]): "meld_part",
        (bruna["item_id"], gisela["item_id"]): "meld_part",
        (brisela["item_id"], gisela["item_id"]): "meld_part",
        (brisela["item_id"], bruna["item_id"]): "meld_part",
    }


def test_a_token_an_emblem_and_an_art_card_are_items_no_list_is_built_from(two_days):
    token = one(two_days, "items", item_id=item("Goblin"))
    emblem = one(two_days, "items", name="Chandra, Torch of Defiance Emblem")
    art = one(two_days, "items", name="Lightning Bolt // Lightning Bolt")

    assert (token["component"], token["collectible"]) == ("token", False)
    assert (emblem["component"], emblem["collectible"]) == ("emblem", False)
    assert (art["component"], art["collectible"]) == ("card", False)
    assert one(two_days, "mtg_cards", item_id=art["item_id"])["layout"] == "art_series"
    assert art["item_id"] != item("Lightning Bolt")
    assert not one(two_days, "mtg_printings", product_id=printing("bolt/art"))[
        "playable"
    ]


def test_a_card_that_makes_a_token_is_related_to_it(two_days):
    made = one(two_days, "relations", relation="token")

    assert (made["item_id"], made["related_id"], made["source"]) == (
        item("Krenko's Command"),
        item("Goblin"),
        "scryfall",
    )


def test_a_reversible_printing_is_a_printing_of_the_card_on_its_faces(two_days):
    reversible = one(two_days, "printings", product_id=printing("ring/sld"))

    assert reversible["item_id"] == "268a79bb-a878-5926-8b86-3af97d552149"
    assert len(rows(two_days, "faces", item_id=reversible["item_id"])) == 1
    sides = sorted(
        rows(two_days, "printed_faces", product_id=reversible["product_id"]),
        key=lambda row: row["face"],
    )
    assert [side["artist"] for side in sides] == ["Mark Tedin", "Dan Frazier"]
    assert sides[0]["illustration_id"] != sides[1]["illustration_id"]
    assert (
        one(two_days, "products", product_id=reversible["product_id"])["name"]
        == "Sol Ring // Sol Ring"
    )
    assert one(two_days, "items", item_id=reversible["item_id"])["name"] == "Sol Ring"


def test_a_card_printed_in_several_sets_and_languages_has_a_printing_for_each(two_days):
    bolts = rows(two_days, "printings", item_id=item("Lightning Bolt"))
    sets = {row["set_id"]: row["code"] for row in rows(two_days, "sets")}
    products = {row["product_id"]: row for row in rows(two_days, "products")}

    found = sorted(
        (
            sets[products[row["product_id"]]["set_id"]],
            row["collector_number"],
            row["lang"],
        )
        for row in bolts
    )
    assert found == [
        ("lea", "161", "en"),
        ("ptst", "10p", "en"),
        ("tst", "10", "de"),
        ("tst", "10", "en"),
        ("tst", "10", "en"),
        ("tst", "10", "ja"),
        ("tst", "10", "zh-Hans"),
    ]


def test_a_printing_in_another_language_keeps_the_words_printed_on_it(two_days):
    printed = one(two_days, "printed_faces", product_id=printing("bolt/tst/ja"))

    assert (printed["printed_name"], printed["printed_type_line"]) == (
        "稲妻",
        "インスタント",
    )
    assert printed["printed_text"] == "稲妻は任意の対象に３点のダメージを与える。"
    english = one(two_days, "printed_faces", product_id=printing("bolt/tst"))
    assert (english["printed_name"], english["flavor_text"]) == (
        None,
        "The sparkmage shrieked.",
    )


def test_a_promo_keeps_its_finishes_its_kinds_and_its_stamp(two_days):
    promo = one(two_days, "printings", product_id=printing("bolt/promo"))
    more = one(two_days, "mtg_printings", product_id=promo["product_id"])

    assert (promo["finishes"], promo["rarity"]) == (["foil", "etched"], "rare")
    assert json.loads(promo["extra"])["promo_types"] == ["prerelease", "datestamped"]
    assert (more["promo"], more["security_stamp"], more["playable"]) == (
        True,
        "oval",
        True,
    )
    assert one(two_days, "printings", product_id=printing("bolt/tst"))["finishes"] == [
        "nonfoil",
        "foil",
    ]
    assert not one(two_days, "mtg_printings", product_id=printing("bolt/tst"))["promo"]


def test_a_printing_is_sold_in_each_market_its_source_says_and_no_other(two_days):
    everywhere = one(two_days, "products", product_id=printing("bolt/tst"))
    digital = one(two_days, "products", product_id=printing("crab"))
    paper = one(two_days, "products", product_id=printing("bolt/promo"))

    assert everywhere["markets"] == ["paper", "mtgo", "arena"]
    assert digital["markets"] == ["arena"]
    assert paper["markets"] == ["paper"]
    assert one(two_days, "mtg_printings", product_id=digital["product_id"])["digital"]
    assert (digital["product_type"], digital["released_at"]) == (
        "printing",
        date(2018, 7, 14),
    )


def test_a_printing_no_tournament_allows_is_kept_and_marked(two_days):
    gold = one(two_days, "mtg_printings", border="gold")

    assert gold["playable"] is False
    assert one(two_days, "printings", product_id=gold["product_id"])["item_id"] == item(
        "Black Lotus"
    )


def test_each_illustration_names_its_artists_and_the_first_printing_that_bore_it(
    two_days,
):
    art = one(two_days, "printed_faces", product_id=printing("bolt/tst"))[
        "illustration_id"
    ]

    found = one(two_days, "illustrations", illustration_id=art)
    assert found["artists"] == ["Christopher Rush"]
    assert found["first_product_id"] == printing("bolt/lea/first")


def test_a_set_knows_its_parent_and_what_kind_of_set_it_is(two_days):
    tokens = one(two_days, "sets", code="ttst")

    assert (tokens["name"], tokens["set_type"], tokens["released_at"]) == (
        "Test Set Tokens",
        "token",
        date(2026, 1, 16),
    )
    assert (
        tokens["parent_set_id"]
        == set_of("tst")
        == one(two_days, "sets", code="tst")["set_id"]
    )
    assert one(two_days, "sets", code="tst")["parent_set_id"] is None
    assert (
        json.loads(one(two_days, "sets", code="lea")["extra"])["nonfoil_only"] is True
    )
    assert len(rows(two_days, "sets")) == 8


def test_a_set_counts_each_collector_number_its_printings_hold_now_once(two_days):
    numbers: dict[str, set[str]] = {}
    for each in catalog.cards(SECOND):
        numbers.setdefault(each["set"], set()).add(each["collector_number"])

    # Test Set's 10 is printed in three languages, and its twin and German printings are
    # gone.
    assert one(two_days, "sets", code="tst")["card_count"] == len(numbers["tst"]) == 14
    assert {row["code"]: row["card_count"] for row in rows(two_days, "sets")} == {
        code: len(held) for code, held in numbers.items()
    }


# Legality.


def test_a_banned_and_a_restricted_card_are_what_their_most_bound_printing_says(
    two_days,
):
    lotus = {
        row["format"]: row["status"]
        for row in rows(two_days, "legalities", item_id=item("Black Lotus"))
    }

    assert (lotus["vintage"], lotus["legacy"], lotus["commander"], lotus["modern"]) == (
        "restricted",
        "banned",
        "banned",
        "not_legal",
    )
    assert build.status("Black Lotus", "vintage", root=two_days) == "restricted"
    assert build.status("sol ring", "EDH", root=two_days) == "legal"
    assert build.status("Storm Crow", "modern", root=two_days) == "unknown"


def test_a_format_played_in_one_market_has_its_statuses_there_and_the_rest_everywhere(
    two_days,
):
    found = {(row["format"], row["market"]) for row in rows(two_days, "legalities")}

    assert {
        ("historic", "arena"),
        ("penny", "mtgo"),
        ("commander", "all"),
        ("vintage", "all"),
    } <= found
    assert len({fmt for fmt, _market in found}) == len(found) == 9
    assert one(two_days, "formats", format="historic")["markets"] == ["arena"]
    assert one(two_days, "formats", format="historic")["legality_source"] == "scryfall"
    assert (
        one(two_days, "legalities", item_id=item("crab"), format="historic")["status"]
        == "legal"
    )


def test_a_status_that_changed_between_two_captures_is_kept_with_the_day_each_held_from(
    two_days,
):
    fire = item("Fire // Ice")

    assert (
        one(two_days, "legalities", item_id=fire, format="pauper")["status"] == "banned"
    )
    was, now = sorted(
        rows(two_days, "legality_history", item_id=fire, format="pauper"),
        key=lambda row: row["valid_from"],
    )
    assert (was["status"], was["valid_from"], was["valid_to"]) == (
        "legal",
        date(2026, 12, 1),
        date(2026, 12, 2),
    )
    assert (now["status"], now["valid_from"], now["valid_to"]) == (
        "banned",
        date(2026, 12, 2),
        None,
    )
    assert (now["valid_from_basis"], now["recorded_at"], now["announcement_url"]) == (
        "observed",
        SECOND,
        None,
    )
    assert len(rows(two_days, "legality_history", item_id=fire, format="legacy")) == 1


def test_a_change_a_person_recorded_holds_from_the_day_it_took_effect(decided):
    root, _made = decided

    announced = one(
        root,
        "legality_history",
        item_id=item("Lightning Bolt"),
        format="modern",
        valid_from_basis="announced",
    )
    assert (announced["status"], announced["valid_from"]) == (
        "banned",
        date(2026, 12, 5),
    )
    assert announced["recorded_at"] == datetime(2026, 11, 24, tzinfo=UTC)
    assert announced["announcement_url"] == ANNOUNCED
    # The table of what holds now is what the newest capture says.
    assert (
        one(root, "legalities", item_id=item("Lightning Bolt"), format="modern")[
            "status"
        ]
        == "legal"
    )


def test_a_format_curation_does_not_define_is_said_and_left_out(two_days):
    (found,) = golden()[1].quality["catalog"].findings

    assert (found.test, found.gate, found.level, found.failures) == (
        "mtg_format_undefined",
        "format_undefined",
        "warn",
        1,
    )
    assert golden()[1].held == ()
    assert rows(two_days, "legalities", format="tinyleaders") == []
    assert rows(two_days, "formats", format="tinyleaders") == []


def test_rulings_are_kept_for_the_cards_the_catalog_holds(two_days):
    found = sorted(rows(two_days, "rulings"), key=lambda row: row["published_at"])

    assert [(row["item_id"], row["source"], row["published_at"]) for row in found] == [
        (item("Lightning Bolt"), "wotc", date(2010, 6, 15)),
        (item("Lightning Bolt"), "scryfall", date(2021, 3, 19)),
    ]
    assert found[1]["text"] == "The damage is dealt as the spell resolves."
    assert len(found[0]["text_sha256"]) == 64


# What the other sources add.


def test_the_other_sources_ids_are_matched_to_the_printing_scryfall_names(two_days):
    bolt = printing("bolt/tst")
    found = {
        (row["source"], row["external_id"])
        for row in rows(two_days, "external_ids", riffle_id=bolt)
    }

    assert found == {
        ("scryfall", uid("printing/bolt/tst")),
        ("mtgo", "41001"),
        ("mtgo", "41002"),
        ("tcgplayer", "500001"),
        ("cardmarket", "600001"),
        ("multiverse", "800001"),
        ("mtgjson", uid("mtgjson/bolt/tst")),
    }
    assert one(two_days, "external_ids", source="tcgplayer", external_id="500004")[
        "riffle_id"
    ] == printing("bolt/promo")
    assert one(two_days, "external_ids", source="arena", external_id="70002")[
        "riffle_id"
    ] == printing("crab")


def test_both_sides_of_a_card_in_mtgjson_find_the_one_printing(two_days):
    fire = "Fire // Ice/tst/1/en"

    for side in "ab":
        found = one(
            two_days,
            "external_ids",
            source="mtgjson",
            external_id=uid(f"mtgjson/{fire}/{side}"),
        )
        assert found["riffle_id"] == printing(fire)


def test_an_id_two_printings_claim_is_left_out_and_counted(two_days):
    assert rows(two_days, "external_ids", source="arena", external_id="70001") == []
    assert (
        rows(two_days, "external_ids", source="tcgplayer", external_id="500003") == []
    )

    # The price sources' ids are counted beside the catalog's, each as "<source>
    # prices".
    held = build.manifest(golden()[1].id, root=two_days)["matching"]
    matching = {
        each["source"]: each for each in held if not each["source"].endswith(" prices")
    }
    assert matching == {
        "cardmarket": {
            "source": "cardmarket",
            "ids": 2,
            "matched": 1,
            "unmatched": 1,
            "ambiguous": 0,
        },
        "mtgjson": {
            "source": "mtgjson",
            "ids": 8,
            "matched": 7,
            "unmatched": 1,
            "ambiguous": 0,
        },
        "tcgplayer": {
            "source": "tcgplayer",
            "ids": 4,
            "matched": 2,
            "unmatched": 1,
            "ambiguous": 1,
        },
    }


def test_a_person_settles_whose_id_an_ambiguous_one_is(decided):
    root, _made = decided

    assert one(root, "external_ids", source="arena", external_id="70001")[
        "riffle_id"
    ] == printing("bolt/tst")


def test_sealed_products_come_from_mtgjson_under_its_ids(two_days):
    pack = one(two_days, "products", product_id=PACK)
    sealed = one(two_days, "sealed", product_id=PACK)

    assert (pack["product_type"], pack["name"], pack["markets"]) == (
        "sealed",
        "Test Set Draft Booster Pack",
        ["paper"],
    )
    assert (pack["set_id"], pack["released_at"]) == (set_of("tst"), date(2026, 1, 16))
    assert (
        sealed["sealed_type"],
        sealed["card_count"],
        json.loads(sealed["extra"]),
    ) == (
        "booster_pack",
        15,
        {"subtype": "draft"},
    )
    assert names(rows(two_days, "products", product_type="sealed")) == [
        "Test Set Bundle",
        "Test Set Draft Booster Box",
        "Test Set Draft Booster Pack",
        "Test Set Starter Deck",
    ]
    assert (
        one(two_days, "external_ids", source="tcgplayer", external_id="900001")[
            "riffle_id"
        ]
        == PACK
    )
    assert (
        one(
            two_days, "external_ids", source="mtgjson_sealed", external_id=catalog.PACK
        )["riffle_id"]
        == PACK
    )


def test_what_a_sealed_product_holds_is_listed_with_each_choice_the_buyer_cannot_make(
    two_days,
):
    bundle = one(two_days, "products", name="Test Set Bundle")["product_id"]
    found = sorted(
        rows(two_days, "contents", product_id=bundle),
        key=lambda row: (row["config"], row["line"]),
    )

    assert [
        (
            row["config"],
            row["contains_kind"],
            row["contains_id"],
            row["contains_name"],
            row["finish"],
            row["qty"],
        )
        for row in found
    ] == [
        (0, "card", printing("bolt/promo"), "Lightning Bolt", "foil", 1),
        (0, "sealed", PACK, "Test Set Draft Booster Pack", None, 8),
        (0, "other", None, "Spindown life counter", None, 1),
        (1, "card", printing("Fire // Ice/tst/1/en"), "Fire // Ice", "nonfoil", 1),
        (2, "card", printing("command"), "Krenko's Command", "nonfoil", 1),
    ]
    box = one(two_days, "products", name="Test Set Draft Booster Box")["product_id"]
    assert [
        (row["contains_id"], row["qty"])
        for row in rows(two_days, "contents", product_id=box)
    ] == [(PACK, 36)]


def test_a_packs_sheets_and_slots_are_kept_with_their_weights(two_days):
    sheets = {
        (row["sheet"], row["contains_id"], row["finish"]): row["weight"]
        for row in rows(two_days, "booster_sheets", product_id=PACK)
    }
    slots = {
        (row["variant"], row["sheet"]): (row["count"], row["variant_weight"])
        for row in rows(two_days, "booster_slots", product_id=PACK)
    }

    assert sheets == {
        ("common", printing("bolt/tst"), "nonfoil"): 3,
        ("common", printing("command"), "nonfoil"): 2,
        ("rare", printing(f"{VALKI}/tst/3/en"), "nonfoil"): 1,
        ("rare", printing("gisela"), "nonfoil"): 2,
        ("foil", printing("bolt/tst"), "foil"): 1,
    }
    assert slots == {
        (1, "common"): (10, 7),
        (1, "rare"): (1, 7),
        (1, "foil"): (1, 7),
        (2, "common"): (11, 1),
        (2, "rare"): (1, 1),
    }


def test_a_cards_names_in_other_languages_come_from_mtgjson_face_by_face(two_days):
    found = {
        (row["item_id"], row["face"], row["lang"]): (
            row["name"],
            row["type_line"],
            row["source"],
            row["official"],
        )
        for row in rows(two_days, "item_translations")
    }

    assert found == {
        (item("Lightning Bolt"), 0, "ja"): ("稲妻", "インスタント", "mtgjson", True),
        (item("Lightning Bolt"), 0, "de"): (
            "Blitzschlag",
            "Spontanzauber",
            "mtgjson",
            True,
        ),
        # A language curation has no tag for is kept as one the source does not say.
        (item("Lightning Bolt"), 0, "und"): ("pe'bIl", None, "mtgjson", True),
        (item("Fire // Ice"), 0, "de"): ("Feuer", "Spontanzauber", "mtgjson", True),
        (item("Fire // Ice"), 1, "de"): ("Eis", "Spontanzauber", "mtgjson", True),
    }


# Which columns come from where, and the gates.


def test_every_contract_table_is_built_and_those_magic_has_no_source_for_are_empty(
    two_days,
):
    built = {
        table.table: table.rows
        for table in golden()[1].tables
        if table.dataset == "catalog"
    }

    assert len(built) == 55
    filled = {name for name, count in built.items() if count}
    assert filled == {
        "games",
        "formats",
        "sets",
        "items",
        "cards",
        "faces",
        "relations",
        "products",
        "printings",
        "printed_faces",
        "illustrations",
        "sealed",
        "contents",
        "booster_sheets",
        "booster_slots",
        "external_ids",
        "merges",
        "legalities",
        "legality_history",
        "text_history",
        "rulings",
        "item_translations",
        "mtg_cards",
        "mtg_printings",
    }
    assert {
        "units",
        "profiles",
        "kits",
        "paints",
        "symbols",
        "tags",
        "documents",
        "glossary_terms",
        "item_embeddings",
    } <= set(built)


def test_every_column_says_whose_value_it_is(two_days):
    origins = {
        (model.name, column.name): column.origin
        for model in build.declared().released()
        if model.dataset == "catalog"
        for column in model.columns
    }

    assert origins["items", "item_id"] == "riffle"
    assert origins["items", "name"] == "scryfall"
    assert origins["cards", "rules_text"] == "scryfall"
    assert origins["sealed", "sealed_type"] == "mtgjson"
    assert origins["booster_sheets", "weight"] == "mtgjson"
    assert origins["printings", "first_seen"] == "riffle"
    assert set(origins.values()) <= {
        "riffle",
        "scryfall",
        "mtgjson",
        "scryfall,mtgjson",
        "curation",
        "fabcube",
        "legion",
    }


def test_the_build_ran_every_test_of_the_project_and_each_guards_the_catalog(two_days):
    made = golden()[1]
    declared = json.loads(
        (made.path / "dbt" / "manifest.json").read_text(encoding="utf-8")
    )["nodes"]

    # A public build runs every test but those of the private dataset's models.
    owned = {
        key
        for key, node in declared.items()
        if "private" in node["tags"] and node["resource_type"] == "model"
    }
    tests = [
        node
        for node in declared.values()
        if node["resource_type"] == "test"
        and not owned & set(node["depends_on"]["nodes"])
    ]
    guarding = [
        check
        for check in build.declared().checks.values()
        if "catalog" in check.datasets
    ]
    assert made.quality["catalog"].tests > 250
    ran = json.loads(
        (made.path / "dbt" / "test_results.json").read_text(encoding="utf-8")
    )["results"]
    assert len(ran) == len(tests)
    assert {check.gate for check in guarding} == {
        "catalog_rows_lost",
        "required_values_missing",
        "duplicate_keys",
        "values_out_of_domain",
        "unresolved_rows",
        "known_items_wrong",
        "feed_stale",
        "format_undefined",
        "match_rate_fell",
        "seeds_in_doubt",
    }


def test_a_later_build_of_the_same_captures_passes_the_gates_against_the_build_before(
    decided,
):
    root, made = decided

    assert made.held == ()
    assert build.current("catalog", root=root) == made.id
    assert {found.gate for found in made.quality["catalog"].findings} == {
        "format_undefined",
        "feed_stale",
    }


def test_a_feed_staler_than_it_has_ever_gone_is_said_and_holds_nothing(
    decided,
):
    _root, made = decided

    (stale,) = [
        found
        for found in made.quality["catalog"].findings
        if found.gate == "feed_stale"
    ]
    # Three days on, every feed captured on both days is older than its one gap:
    # Scryfall's bulk file, three price lists, a price archive's days, and an event's
    # page.
    assert (stale.level, stale.dimension, stale.failures) == ("warn", "timeliness", 6)


def test_a_build_that_lost_rows_or_lacks_a_known_item_is_held_and_the_catalog_stays(
    troubled,
):
    root, first, made = troubled

    # The datasets built from the catalog lose rows with it, and are held too.
    assert "catalog" in made.held
    assert build.current("catalog", root=root) == first.id
    assert made.current["catalog"] == first.id
    found = {(each.gate, each.level) for each in made.quality["catalog"].findings}
    assert found == {
        ("catalog_rows_lost", "hold"),
        ("known_items_wrong", "hold"),
        ("format_undefined", "warn"),
    }
    lost = {
        each.test
        for each in made.quality["catalog"].findings
        if each.gate == "catalog_rows_lost"
    }
    assert {
        "keeps_rows_items_",
        "keeps_rows_printings_",
        "keeps_rows_products_",
    } <= lost
    assert len(rows(root, "printings")) == 34
    assert len(rows(root, "printings", made.id)) < 34
