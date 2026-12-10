"""Notes as files: front matter, the fenced list, buy lines, and conflict copies."""

import os
from pathlib import Path

import pytest

from riffle.common import markdown

NOTE = """---
game: mtg
format: Commander
colors: [U, G]
aliases: [Aesi Lands, Tricky Terrain]   # a comment
commander: Aesi, Tyrant of Gyre Strait
tags:
  - mtg
---

## Moxfield import

```
Deck
1 Sol Ring
```
"""


def test_front_matter_reads_scalars_both_kinds_of_list_and_drops_a_trailing_comment():
    held = markdown.front_matter(NOTE)

    assert held["colors"] == ["U", "G"]
    assert held["aliases"] == ["Aesi Lands", "Tricky Terrain"]
    assert held["commander"] == "Aesi, Tyrant of Gyre Strait"
    assert held["tags"] == ["mtg"]


@pytest.mark.parametrize(
    ("text", "expected"),
    [
        ("---\ngame: mtg\n---\n", {"game": "mtg"}),
        (
            "---\r\ngame: mtg\r\ntags: [a, b]\r\n---\r\n",
            {"game": "mtg", "tags": ["a", "b"]},
        ),
        ('---\ngame: "mtg"\n---\n', {"game": "mtg"}),
        ("---\ntitle: 'a # b'\nx: y # c\n---\n", {"title": "a # b", "x": "y"}),
        (
            "---\nsource: https://moxfield.com/decks/abc\n---\n",
            {"source": "https://moxfield.com/decks/abc"},
        ),
        (
            "---\ncommander: Y'shtola, Night's Blessed\n---\n",
            {"commander": "Y'shtola, Night's Blessed"},
        ),
        ("---\ntags:\n  - mtg\n  - 'commander'\n---\n", {"tags": ["mtg", "commander"]}),
        ("---\nempty:\n---\n", {"empty": []}),
        ("---\ncolors: []\n---\n", {"colors": []}),
        ("---\n---\n", {}),
        ("no frontmatter\n", {}),
        ("---\ngame: mtg\nnever closed\n", {}),
        ("---\n  indented: ignored\ngame: mtg\n---\n", {"game": "mtg"}),
    ],
)
def test_front_matter_as_a_person_writes_it_in_obsidian(text, expected):
    assert markdown.front_matter(text) == expected


def test_a_note_s_list_is_the_block_under_its_import_heading():
    assert markdown.block(NOTE) == "Deck\n1 Sol Ring\n"


def test_a_heading_containing_important_is_not_an_import_heading():
    text = (
        "## Important interactions\n\n```\n1 Combo Piece\n```\n\n"
        "## Moxfield import\n\n```\n1 Sol Ring\n```\n"
    )
    assert markdown.block(text) == "1 Sol Ring\n"


@pytest.mark.parametrize(
    "heading",
    ["## Moxfield import", "### Moxfield Import", "# IMPORT", "## Arena import list"],
)
def test_an_import_heading_is_any_heading_that_says_import(heading):
    text = f"```\nprose, not cards\n```\n\n{heading}\n\n```text\n1 Sol Ring\n```\n"
    assert markdown.block(text) == "1 Sol Ring\n"


def test_without_an_import_heading_the_first_block_that_is_mostly_cards_is_the_list():
    text = (
        "```python\nprint('hi')\n```\n\n```\n4 Lightning Bolt\n20 Mountain\nnote: "
        "fine\n```\n"
    )

    assert markdown.block(text) == "4 Lightning Bolt\n20 Mountain\nnote: fine\n"
    assert markdown.block("## Important notes\n\n```\nwords\n```\n") is None


@pytest.mark.parametrize(
    "name",
    [
        "aesi-lands [conflicted].md",
        "aesi-lands-data [conflicted 2].md",
        "aesi-lands (Someone's conflicted copy 2026-10-02).md",
        "aesi-lands (conflicted copy 2026-10-02 061151).md",
        "aesi-lands.sync-conflict-20261002-061151-ABCDEFG.md",
    ],
)
def test_each_sync_service_s_conflict_copy_is_told_by_its_name(name):
    assert markdown.is_conflict(Path(name))


@pytest.mark.parametrize(
    "name",
    [
        "Zuko, Conflicted.md",
        "conflicted-copy.md",
        "aesi-lands.md",
        "a [conflicted].txt",
    ],
)
def test_a_name_that_only_looks_like_a_conflict_is_not_one(name):
    assert not markdown.is_conflict(Path(name))


def test_the_walk_is_sorted_and_never_enters_a_skipped_or_hidden_folder(
    tmp_path, monkeypatch
):
    for folder in ("b", "a", "_generated/cards", "_log", "a/archetypes", ".hidden"):
        (tmp_path / folder).mkdir(parents=True, exist_ok=True)
        (tmp_path / folder / "x.md").write_text("")
    entered = []
    walk = os.walk

    def recorded(top, *args, **kwargs):
        for at, folders, names in walk(top, *args, **kwargs):
            entered.append(os.path.relpath(at, tmp_path))
            yield at, folders, names

    monkeypatch.setattr(os, "walk", recorded)

    found = list(markdown.notes(tmp_path, dots=False))
    assert found == [tmp_path / "a" / "x.md", tmp_path / "b" / "x.md"]
    assert sorted(entered) == [".", "a", "b"]


def test_a_buy_line_counts_once_if_unticked_game_tagged_and_outside_riffle_s_folders(
    tmp_path,
):
    (tmp_path / "mtg" / "_log").mkdir(parents=True)
    (tmp_path / "a.md").write_text(
        "- [ ] [[Sol Ring]] #mtg/buy\n- [ ] [[Pitch]] #fab/buy\n- [x] [[Rift]] "
        "#mtg/buy\n"
    )
    (tmp_path / "b.md").write_text("- [ ] **[[Sol Ring|the ring]]** · ~$1 #mtg/buy\n")
    (tmp_path / "c [conflicted].md").write_text("- [ ] [[Mana Crypt]] #mtg/buy\n")
    (tmp_path / "mtg" / "_log" / "x.md").write_text(
        "- [ ] [[Cyclonic Rift]] #mtg/buy\n"
    )

    assert markdown.buy_lines(tmp_path, "mtg") == ["Sol Ring"]
    assert markdown.buy_lines(tmp_path, "fab") == ["Pitch"]


def test_a_note_that_cannot_be_read_raises_unless_the_caller_collects_it(tmp_path):
    (tmp_path / "bad.md").write_bytes(b"caf\xe9 [[Sol Ring]] #mtg/buy\n")
    with pytest.raises(UnicodeDecodeError):
        markdown.buy_lines(tmp_path, "mtg")
    unreadable: list[tuple[Path, str]] = []
    assert markdown.buy_lines(tmp_path, "mtg", unreadable) == []
    assert unreadable == [(tmp_path / "bad.md", "not UTF-8")]
