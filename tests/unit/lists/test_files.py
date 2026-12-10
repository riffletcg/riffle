"""The owner's list files: notes and text files read.

Riffle's folders and conflict copies are left alone.
"""

import os
from pathlib import Path

import pytest

from riffle import lists
from riffle.lists import files

NOTE = """---
game: mtg
format: Commander
colors: [U, G]
aliases: [Aesi Lands, Tricky Terrain]   # a comment
commander: Aesi, Tyrant of Gyre Strait
tags:
  - mtg
---

# Aesi Lands

```
not a list
```

## Moxfield import

```
Commander
1 Aesi, Tyrant of Gyre Strait

Deck
1 Sol Ring
2 Forest
```

- [ ] **[[Sol Ring]]** · ~$1 #mtg/buy
- [x] **[[Cyclonic Rift]]** · ~$30 #mtg/buy
- [ ] **[[buy-list|Buy List]]** is not tagged
"""


def note(folder: Path, name: str, text: str = NOTE) -> Path:
    path = folder / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    return path


def test_a_note_s_list_is_the_block_under_its_import_heading_and_its_format_lower_case(
    tmp_path,
):
    listed = lists.from_file(note(tmp_path, "aesi-lands.md"))

    assert listed.text.startswith("Commander\n1 Aesi")
    assert (listed.name, listed.game, listed.format) == (
        "aesi-lands",
        "mtg",
        "commander",
    )


def test_a_stub_a_note_of_no_game_and_a_note_with_no_block_are_not_lists(tmp_path):
    stub = note(
        tmp_path, "stub.md", "---\ngame: mtg\n---\n\n## Moxfield import\n\n```\n\n```\n"
    )
    gameless = note(tmp_path, "plain.md", NOTE.replace("game: mtg\n", ""))
    blockless = note(tmp_path, "empty.md", "---\ngame: mtg\n---\n\nNothing yet.\n")

    assert [files.from_note(path) for path in (stub, gameless, blockless)] == [
        None,
        None,
        None,
    ]
    with pytest.raises(lists.NotAList):
        lists.from_file(stub)


def test_a_text_file_saved_on_windows_with_a_byte_order_mark_reads_like_any_other(
    tmp_path,
):
    path = tmp_path / "burn.txt"
    path.write_bytes(b"\xef\xbb\xbf4 Lightning Bolt\r\n20 Mountain\r\n")

    listed = lists.from_file(path)
    entries = lists.parse(listed.text, listed.game).entries

    assert [each.name for each in entries] == ["Lightning Bolt", "Mountain"]


def test_the_walk_never_enters_riffle_s_folders_or_the_folders_of_notes_about_lists(
    tmp_path, monkeypatch
):
    for folder in (
        "commander",
        "_generated/cards",
        "_log",
        "commander/archetypes",
        "matchups",
    ):
        note(tmp_path / folder, "x.md")
    entered = []
    walk = os.walk

    def recorded(top, *args, **kwargs):
        for at, folders, names in walk(top, *args, **kwargs):
            entered.append(os.path.relpath(at, tmp_path))
            yield at, folders, names

    monkeypatch.setattr(os, "walk", recorded)

    assert [each.path for each in lists.folder(tmp_path).lists] == [
        tmp_path / "commander" / "x.md"
    ]
    assert sorted(entered) == [".", "commander"]


def test_a_list_in_a_hidden_folder_is_found_and_a_conflict_copy_is_never_read(tmp_path):
    note(tmp_path / ".data", "hidden.md")
    note(tmp_path, "aesi [conflicted].md")

    assert [each.name for each in lists.folder(tmp_path).lists] == ["hidden"]


def test_a_note_that_is_not_utf_8_is_named_and_the_rest_are_read(tmp_path):
    note(tmp_path, "good.md")
    (tmp_path / "bad.md").write_bytes(b"\xff\xfe")

    found = lists.folder(tmp_path)

    assert [each.name for each in found.lists] == ["good"]
    assert found.unreadable == [(tmp_path / "bad.md", "not UTF-8")]


def test_a_list_is_found_by_the_path_to_its_note_or_text_or_by_its_name(tmp_path):
    held = note(tmp_path / "commander", "aesi-lands.md")
    (tmp_path / "burn.txt").write_text("4 Lightning Bolt\n", encoding="utf-8")

    assert lists.find(tmp_path, "aesi-lands").path == held
    assert lists.find(tmp_path, str(held)).path == held
    assert lists.find(tmp_path, str(tmp_path / "burn.txt")).name == "burn"
    with pytest.raises(LookupError, match="no list named 'nothing'"):
        lists.find(tmp_path, "nothing")


def test_only_an_unticked_buy_line_tagged_for_the_game_outside_riffle_s_folders_counts(
    tmp_path,
):
    note(tmp_path, "a.md")
    note(tmp_path, "b [conflicted].md", "- [ ] [[Mana Crypt]] #mtg/buy\n")
    note(tmp_path / "mtg" / "_log", "x.md", "- [ ] [[Cyclonic Rift]] #mtg/buy\n")
    note(tmp_path, "c.md", "- [ ] [[Sol Ring]] #mtg/buy\n- [ ] [[Pitch]] #fab/buy\n")

    assert lists.buy_lines(tmp_path) == ["Sol Ring"]
    assert lists.buy_lines(tmp_path, "fab") == ["Pitch"]
