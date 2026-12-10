"""The notes' pages: one a list, one a linked card, and one a format the lists use."""

import dataclasses
from pathlib import Path

import pytest

from riffle import lists, notes
from tests.build.support import owned

BURN = Path("decks", "_generated", "burn-data.md")
CARDS = Path("_generated", "cards")


@pytest.fixture
def root() -> Path:
    return owned()[0]


@pytest.fixture
def modern(root, monkeypatch):
    """Name the owner's list as a Modern deck."""
    kept = [
        dataclasses.replace(each, format="modern") for each in lists.owned(root=root)
    ]
    monkeypatch.setattr(lists, "owned", lambda *_args, **_kwargs: kept)


def page(folder: Path, *parts: str | Path) -> str:
    return folder.joinpath(*parts).read_text(encoding="utf-8")


def test_a_list_s_page_links_each_line_s_card_and_says_what_is_owned(root, tmp_path):
    notes.export("current", tmp_path, root=root)

    said = page(tmp_path, BURN)
    assert "Owned: 5 of 8 copies; 3 to buy." in said
    assert "| 4 | [[Lightning Bolt]] | 4 |" in said
    assert "| 2 | [[Fire\\|Fire // Ice]] | 0 |" in said
    assert "The list names no format, so it is not checked." in said


def test_a_list_s_page_gives_its_format_check_in_words(root, tmp_path, modern):
    notes.export("current", tmp_path, root=root)

    said = page(tmp_path, BURN)
    assert "Checked against Modern: 3 problems." in said
    assert "- “Sol Ring” is not legal in modern (paper)." in said


def test_a_format_s_page_names_its_lists_and_each_card_s_standing(
    root, tmp_path, modern
):
    notes.export("current", tmp_path, root=root)

    said = page(tmp_path, "_generated", "formats", "modern.md")
    assert "# Modern" in said
    assert "[[burn-data]]" in said
    assert "| [[Sol Ring]] | Not legal |" in said
    assert "| [[Lightning Bolt]] | Legal |" in said


def test_a_card_s_page_shows_each_face_with_its_cost_and_stats(root, tmp_path):
    (tmp_path / "plans.md").write_text(
        "Try [[Delver of Secrets]] next.\n", encoding="utf-8"
    )

    notes.export("current", tmp_path, root=root)

    split = page(tmp_path, CARDS, "Fire.md")
    assert 'aliases: ["Fire // Ice"]' in split
    assert (
        "**Fire** {1}{R}  \nInstant" in split and "**Ice** {1}{U}  \nInstant" in split
    )
    delver = page(tmp_path, CARDS, "Delver of Secrets.md")
    assert (
        "Creature — Human Wizard · 1/1" in delver
        and "Creature — Human Insect · 3/2" in delver
    )


def test_a_card_s_page_lists_the_copies_owned_by_printing(root, tmp_path):
    notes.export("current", tmp_path, root=root)

    assert "Owned: 4 (3 TST 10, 1 TST 10 foil)." in page(
        tmp_path, CARDS, "Lightning Bolt.md"
    )
    assert "Not owned." in page(tmp_path, CARDS, "Fire.md")


def test_a_card_s_price_keeps_its_day_until_it_moves_by_a_cent(root, tmp_path):
    notes.export("current", tmp_path, root=root)
    bolt = tmp_path / CARDS / "Lightning Bolt.md"
    said = bolt.read_text(encoding="utf-8")
    assert "Price on 2026-12-02: $1.19 paper" in said

    bolt.write_text(said.replace("2026-12-02", "2026-11-30"), encoding="utf-8")
    kept = notes.export("current", tmp_path, root=root)
    assert (
        bolt in kept.unchanged
        and "Price on 2026-11-30: $1.19 paper" in bolt.read_text(encoding="utf-8")
    )

    bolt.write_text(
        said.replace("2026-12-02", "2026-11-30").replace("$1.19", "$1.20"),
        encoding="utf-8",
    )
    notes.export("current", tmp_path, root=root)
    assert "Price on 2026-12-02: $1.19 paper" in bolt.read_text(encoding="utf-8")


def test_a_card_links_by_its_safe_name_under_its_own():
    assert notes.link("Sol Ring") == "[[Sol Ring]]"
    assert notes.link("Fire // Ice") == "[[Fire|Fire // Ice]]"
    assert (
        notes.link("Summon: Bahamut", table=True)
        == "[[Summon Bahamut\\|Summon: Bahamut]]"
    )


def test_no_other_code_of_the_notes_writes_a_link():
    package = Path(notes.__file__).parent
    found = [
        each.name
        for each in package.glob("*.py")
        if "[[" in each.read_text(encoding="utf-8")
    ]

    assert found == []
