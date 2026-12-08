"""The write contract: a person's notes are read and never written.

Riffle writes only its own folders.
"""

from pathlib import Path

import pytest

from riffle import notes
from tests.build.support import owned

BURN = Path("decks", "_generated", "burn-data.md")
CARDS = Path("_generated", "cards")


@pytest.fixture
def root() -> Path:
    return owned()[0]


def everything(folder: Path) -> dict[Path, bytes]:
    return {
        each: each.read_bytes() for each in sorted(folder.rglob("*")) if each.is_file()
    }


def test_only_riffle_s_own_folders_are_written_and_a_person_s_note_is_read_not_written(
    root, tmp_path
):
    (tmp_path / "decks").mkdir()
    (tmp_path / "decks" / "burn.md").write_text(
        "Burn, with [[Delver of Secrets]] in mind.\n", encoding="utf-8"
    )
    before = everything(tmp_path)

    done = notes.export("current", tmp_path, root=root)

    after = everything(tmp_path)
    assert {path: after[path] for path in before} == before
    assert all(
        "_generated" in path.relative_to(tmp_path).parts
        for path in set(after) - set(before)
    )
    assert (tmp_path / CARDS / "Delver of Secrets.md").exists()
    assert sorted(done.written) == sorted(set(after) - set(before))


def test_the_same_data_a_day_later_writes_nothing(root, tmp_path):
    first = notes.export("current", tmp_path, root=root)

    again = notes.export("current", tmp_path, root=root)

    assert again.written == [] and again.pruned == []
    assert sorted(again.unchanged) == sorted(first.written)


def test_a_missing_note_is_written_again(root, tmp_path):
    notes.export("current", tmp_path, root=root)
    (tmp_path / BURN).unlink()

    done = notes.export("current", tmp_path, root=root)

    assert done.written == [tmp_path / BURN]


def test_a_stale_note_is_pruned_but_never_a_readme(root, tmp_path):
    stale = [
        tmp_path / "_generated" / "old.md",
        tmp_path / "gone" / "_generated" / "gone-data.md",
    ]
    readme = tmp_path / "_generated" / "README.md"
    for each in [*stale, readme]:
        each.parent.mkdir(parents=True, exist_ok=True)
        each.write_text("old\n", encoding="utf-8")

    done = notes.export("current", tmp_path, root=root)

    assert sorted(done.pruned) == sorted(stale)
    assert not any(each.exists() for each in stale) and readme.exists()


def test_a_note_is_written_whole_or_not_at_all(root, tmp_path, monkeypatch):
    notes.export("current", tmp_path, root=root)
    bolt = tmp_path / CARDS / "Lightning Bolt.md"
    bolt.write_text("the old note\n", encoding="utf-8")

    def broken(_self, _target):
        raise OSError(28, "No space left on device")

    monkeypatch.setattr(Path, "replace", broken)
    with pytest.raises(notes.NotWritten, match=r"Lightning Bolt\.md"):
        notes.export("current", tmp_path, root=root)

    assert bolt.read_text(encoding="utf-8") == "the old note\n"
    assert not [each for each in (tmp_path / CARDS).iterdir() if each.suffix == ".part"]


def test_a_conflict_copy_is_named_and_never_read(root, tmp_path):
    copy = tmp_path / "plans [conflicted].md"
    copy.write_text("[[Delver of Secrets]]\n", encoding="utf-8")
    kept = tmp_path / CARDS / "Sol Ring [conflicted 2].md"
    kept.parent.mkdir(parents=True)
    kept.write_text("an edit made twice\n", encoding="utf-8")

    done = notes.export("current", tmp_path, root=root)

    assert dict(done.unread) == {copy: "a conflict copy", kept: "a conflict copy"}
    assert not (tmp_path / CARDS / "Delver of Secrets.md").exists() and kept.exists()


def test_a_note_that_is_not_utf8_is_skipped_and_named_and_the_rest_carries_on(
    root, tmp_path
):
    latin = tmp_path / "café.md"
    latin.write_bytes("[[Delver of Secrets]] in the café\n".encode("latin-1"))

    done = notes.export("current", tmp_path, root=root)

    assert done.unread == [(latin, "not UTF-8")]
    assert (tmp_path / BURN).exists() and not (
        tmp_path / CARDS / "Delver of Secrets.md"
    ).exists()


def test_a_card_a_person_s_note_is_named_for_gets_no_card_note(root, tmp_path):
    (tmp_path / "Sol Ring.md").write_text(
        "My own note on the ring.\n", encoding="utf-8"
    )

    notes.export("current", tmp_path, root=root)

    assert (
        not (tmp_path / CARDS / "Sol Ring.md").exists()
        and (tmp_path / CARDS / "Lightning Bolt.md").exists()
    )


def test_card_notes_turned_off_are_removed(root, tmp_path):
    first = notes.export("current", tmp_path, root=root)
    cards = sorted(each for each in first.written if CARDS.parts[-1] in each.parts)

    done = notes.export("current", tmp_path, cards=False, root=root)

    assert cards and sorted(done.pruned) == cards
    assert (tmp_path / BURN).exists() and not (tmp_path / CARDS).exists()
