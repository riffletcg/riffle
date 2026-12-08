"""The deck commands read the catalog through open_catalog.

Without one, they exit 1 saying what to run.
"""

import json

import pytest

from riffle import config
from riffle.store import postgres
from tests.cli.conftest import document, lines
from tests.conftest import invoke, write_burn

DECK = "4 Lightning Bolt\n1 Sol Ring\n2 Not A Card\n\n1 Cyclonic Rift\n"


@pytest.fixture
def deck(tmp_path):
    path = tmp_path / "burn.txt"
    path.write_text(DECK)
    return str(path)


def test_own_lists_what_to_buy(deck, opened):
    result = invoke("own", deck)
    assert result.exit_code == 0, result.output
    assert (
        "○  4  Lightning Bolt" in result.output
        and "unmatched: Not A Card" in result.output
    )
    assert opened == ["open", "close"]


def test_own_on_arena_counts_wildcards(deck, opened, data_dir):
    arena = data_dir / "arena-collection.txt"
    arena.parent.mkdir(parents=True)
    arena.write_text("1 Sol Ring\n")
    result = invoke("own", deck, "--arena")
    assert result.exit_code == 0, result.output
    assert "wildcards: 1 mythic · 4 not on Arena" in result.output


def test_price(deck, opened):
    result = invoke("price", deck)
    assert result.exit_code == 0, result.output
    assert "paper, whole deck    $35.00" in result.output


def test_legal(deck, opened):
    result = invoke("legal", deck, "-f", "modern")
    assert result.exit_code == 3
    assert "Not A Card — not matched to a card" in result.output
    assert "Sol Ring — not legal in modern" in result.output


def test_the_deck_commands_print_one_document_with_json(deck, opened):
    owned = document("own", deck, "--show", "all")
    priced = document("price", deck, "--budget-tix", "100")
    [checked] = document("legal", deck, "-f", "modern", code=3)

    bolt = next(each for each in owned["cards"] if each["name"] == "Lightning Bolt")
    assert (bolt["needed"], bolt["owned"], bolt["status"]) == (4, 0, "buy")
    assert owned["unmatched"] == ["Not A Card"]
    assert (priced["usd_total"], priced["budget_tix"]) == (35.0, 100.0)
    assert (checked["format"], checked["legal"]) == ("modern", False)
    assert {
        "severity": "error",
        "message": "not legal in modern",
        "card": "Sol Ring",
    } in checked["issues"]


def test_export(deck, opened):
    result = invoke("export", deck, "--to", "mtgo")
    assert result.exit_code == 0, result.output
    assert result.output.startswith("4 Lightning Bolt\n1 Sol Ring\n")


def test_own_lists_what_is_owned_beside_what_to_buy_when_asked(deck, opened, data_dir):
    data_dir.mkdir(parents=True)
    (data_dir / "collection.csv").write_text(
        "Name,Set code,Collector number,Foil,Quantity,Scryfall ID\nSol "
        "Ring,M3C,283,normal,1,\n"
    )

    assert "(-a to list what you own too)" in lines("own", deck)
    assert "Own (1)" in lines("own", deck, "-a")
    assert lines("own", deck, "--arena", code=2) == [
        "no Arena collection yet — run: riffle ingest arena <file>"
    ]


def test_price_says_how_far_over_a_budget_the_deck_is(deck, opened):
    tix = document("price", deck)["tix_total"]

    assert (
        lines("price", deck, "--budget-tix", "0")[3]
        == f"  over by {tix:,.2f} a 0-tix budget"
    )


def test_export_writes_a_deck_to_a_file_or_every_deck_to_a_folder(
    deck, mtg, opened, tmp_path
):
    write_burn(mtg)
    one = tmp_path / "burn-mtgo.txt"
    every = tmp_path / "every"

    assert lines("export", deck, "--to", "mtgo", "-o", one) == [
        f"wrote {one}",
        "burn: unmatched (left as written): Not A Card",
    ]
    assert lines("export", "all", "-o", every) == [
        f"wrote {every / 'burn-moxfield.txt'}"
    ]
    assert "--out" in " ".join(lines("export", "all", code=2))


@pytest.mark.parametrize("command", [["own"], ["price"], ["legal"], ["export"]])
def test_without_a_catalog_commands_say_what_to_run(deck, monkeypatch, command):
    def open_catalog():
        raise postgres.Unavailable(
            "no Magic cards in Postgres yet — run: riffle ingest scryfall"
        )

    monkeypatch.setattr(postgres, "open_catalog", open_catalog)
    result = invoke(*command, deck)
    assert result.exit_code == 1
    assert (
        "no Magic cards in Postgres yet — run: riffle ingest scryfall" in result.output
    )


def test_an_offline_sync_writes_the_vault_from_the_catalog(one_deck, opened):
    # every other setting its default
    config.config_path().write_text('vault = "~/vault"\nnotes = "games/tcg"\n')
    result = invoke("sync", "--offline")
    assert result.exit_code == 0, result.output
    assert "1 decks · 2 notes updated · versions changed: burn" in result.output
    assert (
        "card notes: 1 (1 written, 0 removed)" in result.output
    )  # the buy table's Lightning Bolt
    assert (one_deck / "_generated" / "burn-data.md").exists()
    assert opened == ["open", "close"]


@pytest.fixture
def notes(mtg):
    """The test config's vault, with a deck note that links cards in its text."""
    note = (
        "---\ngame: mtg\nformat: modern\n---\n\n[[Sol Ring]] [[Fire|Fire // Ice]]\n\n"
    )
    note += "```\n4 Lightning Bolt\n```\n"
    return write_burn(mtg, note)


def test_check_vault_says_every_link_opens_its_card(notes, opened):
    result = invoke("check", "vault")
    assert result.exit_code == 0, result.output
    assert (
        result.output == "card links: 2 cards linked in ~/vault/games/tcg\n"
        "every card link opens the card's note\n"
    )


def test_check_vault_names_each_link_that_cant_and_exits_3(
    notes, opened, tmp_path, monkeypatch, cat
):
    (notes / "ideas.md").write_text(
        "[[Fire // Ice]] [[Summon: Bahamut]] [[Delver of Secrets // Insectile "
        "Aberration]]"
    )
    (notes.parent.parent / "Summon Bahamut.md").write_text("")
    real = cat.resolve
    monkeypatch.setattr(
        cat,
        "resolve",
        lambda name: "o-bolt" if name == "Delver of Secrets" else real(name),
    )
    result = invoke("check", "vault")
    assert result.exit_code == 3
    assert result.output.splitlines() == [
        "card links: 2 cards linked in ~/vault/games/tcg",
        "  ! [[Fire // Ice]] in 1 note: write [[Fire|Fire // Ice]]",
        "  ! Summon Bahamut: ~/vault/games/Summon Bahamut.md has that name, so the "
        "card has no note",
        "  ! Delver of Secrets // Insectile Aberration: its note would be Delver of "
        "Secrets, which names Lightning Bolt; no note",
        "1 link can't open the card's note; 2 linked cards without a note",
    ]


def test_check_vault_as_json_names_each_link_that_cant(notes, opened):
    (notes / "ideas.md").write_text("[[Fire // Ice]]")
    result = invoke("check", "vault", "--json")
    assert result.exit_code == 3
    found = json.loads(result.stdout)
    assert found == {
        "cards": 2,
        "misses": {"Fire // Ice": {"write": "[[Fire|Fire // Ice]]", "notes": 1}},
        "taken": {},
        "clashes": {},
    }


def test_check_takes_prices_vault_or_collection(plain):
    result = invoke("check", "decks")
    assert result.exit_code == 2
    assert "'decks' is not one of 'prices', 'vault', 'collection'." in plain(
        result.output
    )


def test_card_prints_what_its_note_holds(notes, opened, data_dir, monkeypatch):
    import webbrowser

    data_dir.mkdir(parents=True)
    (data_dir / "collection.csv").write_text(
        "Name,Set code,Collector number,Foil,Quantity,Scryfall ID\nFire // "
        "Ice,DMR,215,normal,2,\n"
    )
    opens: list[str] = []
    monkeypatch.setattr(webbrowser, "open", opens.append)
    result = invoke("card", "fire", "--open")
    assert result.exit_code == 0, result.output
    assert result.output.splitlines() == [
        "Fire // Ice",
        "Fire {1}{R}",
        "  Instant",
        "  Fire deals 2 damage.",
        "Ice {1}{U}",
        "  Instant",
        "  Tap.",
        "  Draw.",
        "Price on 2026-09-21: $1.00 paper, 0.10 tix "
        "(Scryfall's, at the cheapest printing that can be played).",
        "Legal in modern.",  # the one list's format
        "Owned: 2 (2 DMR 215).",
        "https://scryfall.com/card/dmr/215",
    ]
    assert opens == ["https://scryfall.com/card/dmr/215"]
    one = invoke("card", "Sol Ring")
    assert one.output.splitlines()[:3] == [
        "Sol Ring",
        "  Artifact",
        "  {T}: Add {C}{C}.",
    ]
    said = document("card", "fire")
    assert (said["name"], said["url"]) == (
        "Fire // Ice",
        "https://scryfall.com/card/dmr/215",
    )
    assert said["faces"][0] == ["Fire {1}{R}", "Instant", "Fire deals 2 damage."]
    assert said["facts"][-1] == "Owned: 2 (2 DMR 215)."


def test_card_says_when_no_card_has_the_name(notes, opened):
    result = invoke("card", "Fyre")
    assert result.exit_code == 3
    assert result.output == "no card named 'Fyre'\n"
