"""Recognition indexes, from the two days' builds and pictures from a made-up server."""

import hashlib
import json
import shutil
from datetime import timedelta
from functools import cache
from pathlib import Path

import httpx
import pytest
import riffle_core

from riffle import build, pictures
from riffle.build import Build, identity, recognition
from riffle.build.recognition import EXACT, Method, Unfit
from riffle.sources.http import Client
from riffle.sources.pace import Limits
from riffle.sources.pictures import Served
from tests.build import fab
from tests.build.support import copied, golden
from tests.providers.support import NOW, Site
from tests.unit.captures.support import Clock

GAME = "fab"
CURATION = Path(__file__).parents[2] / "curation"
SERVED = Served(
    "fabcube",
    ("images.example",),
    Limits(requests=60, window=timedelta(seconds=60), gap=timedelta(0)),
    1 << 20,
)


def picture(url: str) -> bytes:
    """Make a picture of its own for each address: a PNG header and the address's digest."""
    return b"\x89PNG\r\n\x1a\n" + hashlib.sha256(url.encode()).digest()


@cache
def cached() -> tuple[Path, Build]:
    """Build the two days' store and fill its picture cache, once a test run."""
    root = copied(fab.STORE, "riffle-recognition-")
    made = build.build(root=root, clock=lambda: NOW)
    printings = build.read(made.id, "catalog", "printings", root=root).to_pylist()
    wanted = pictures.wanted(row for row in printings if row["game_id"] == GAME)
    site = Site({each.url: picture(each.url) for each in wanted})
    clock = Clock(NOW)
    done = pictures.fetch(
        wanted,
        [SERVED],
        root=root,
        clock=clock,
        sleep=clock.sleep,
        client=lambda each: Client(each.hosts, transport=httpx.MockTransport(site), clock=clock),
    )
    assert len(done.kept) == len(wanted)
    return root, made


@cache
def loaded() -> recognition.Index:
    root, made = cached()
    made_index = recognition.index(made.id, GAME, root=root)
    riffle_core.load_index(GAME, made_index.data)
    return made_index


def product(printed: str, edition: str, art: str = "none") -> str:
    return identity.derive("fab_printing", f"{printed}:{edition}:{art}")


def scan(printed: str, art: str = "none"):
    """Scan the cached picture of a piece of art, with the text a reader would find on the card."""
    root, _made = cached()
    held = pictures.path(identity.derive("fab_illustration", f"{printed}:{art}"), GAME, root=root)
    settings = riffle_core.ScanSettings(riffle_core.ScanMode.Ask, None, None, 5)
    signals = riffle_core.Signals(printed[:3], printed[3:], "en")
    loaded()
    return riffle_core.recognize(GAME, EXACT.fingerprint(held.read_bytes()), signals, settings)


def test_the_index_says_what_it_was_made_with_and_holds_a_finish_of_each_pictured_printing():
    made = loaded()

    info = riffle_core.load_index("recorded", made.data)

    assert info.problems == []
    assert (info.game, info.model_version, info.metric, info.fingerprint_bytes) == (
        GAME,
        "exact-bytes-1",
        "hamming",
        32,
    )
    assert info.entries == made.entries
    assert made.unpictured == ()


def test_a_printing_whose_art_is_its_own_is_recognised_from_its_picture():
    found = scan("TST020", "extended_art")

    assert found.outcome == riffle_core.Outcome.Accept
    assert found.product_id == product("TST020", "first", "extended_art")
    assert found.model_version == "exact-bytes-1"


def test_the_same_art_in_two_editions_is_asked_about_and_both_are_shown():
    found = scan("TST001")

    assert found.outcome == riffle_core.Outcome.Ask
    assert {each.product_id for each in found.candidates} >= {
        product("TST001", "alpha"),
        product("TST001", "unlimited"),
    }


def test_the_same_build_cache_and_method_give_the_same_bytes():
    root, made = cached()

    assert recognition.index(made.id, GAME, root=root).data == loaded().data


def test_a_printing_without_a_picture_is_left_out_and_named():
    root, made = cached()
    art = identity.derive("fab_illustration", "TST020:extended_art")
    held = pictures.path(art, GAME, root=root)
    kept = held.read_bytes()
    held.unlink()
    try:
        made_index = recognition.index(made.id, GAME, root=root)
    finally:
        held.write_bytes(kept)

    assert made_index.unpictured == (product("TST020", "first", "extended_art"),)
    assert made_index.entries == loaded().entries - 1


def test_a_method_is_any_function_from_a_picture_to_its_stated_size():
    root, made = cached()
    halved = Method(
        "first-half", "1", "hamming", 16, lambda body: recognition.text(hashlib.sha256(body).digest()[:16])
    )
    wrong = Method(
        "wrong-size", "1", "hamming", 16, lambda body: recognition.text(hashlib.sha256(body).digest())
    )

    assert recognition.index(made.id, GAME, root=root, method=halved).model_version == "first-half-1"
    with pytest.raises(Unfit, match="32 bytes, not 16"):
        recognition.index(made.id, GAME, root=root, method=wrong)


def test_a_game_that_declares_no_recognition_is_refused():
    root, made = cached()

    with pytest.raises(Unfit, match="swl declares no recognition"):
        recognition.index(made.id, "swl", root=root)


def test_each_printing_the_index_holds_is_named_with_what_a_person_reads_to_tell_it_apart():
    made = loaded()

    assert made.printings[product("TST020", "first", "extended_art")] == {
        "name": "Gilded Wing",
        "set_code": "TST",
        "collector_number": "020",
        "language": "en",
        "card_id": "TST020",
        "edition": "first",
        "art_variation": "extended_art",
        "pitch": 2,
    }
    assert made.printings[product("TST001", "alpha")]["edition"] == "alpha"
    assert made.printings and not set(made.printings) & set(made.unpictured)


def test_the_index_and_its_printings_are_kept_in_one_folder_under_the_names_the_apps_read(tmp_path):
    root, made = cached()

    loaded().write(recognition.folder(made.id, GAME, root=tmp_path))

    held = recognition.folder(made.id, GAME, root=tmp_path)
    assert sorted(path.name for path in held.iterdir()) == ["printings.json", "recognition.index"]
    assert (held / "recognition.index").read_bytes() == loaded().data
    assert json.loads((held / "printings.json").read_text(encoding="utf-8")) == loaded().printings


def test_a_label_that_names_no_column_of_a_printing_or_a_card_is_refused(tmp_path):
    root, made = cached()
    curated = tmp_path / "curation"
    shutil.copytree(CURATION, curated)
    game = curated / "games" / "fab.toml"
    game.write_text(
        game.read_text(encoding="utf-8").replace("fab_cards.pitch", "sets.pitch"), encoding="utf-8"
    )

    with pytest.raises(Unfit, match="the label pitch names sets.pitch"):
        recognition.index(made.id, GAME, root=root, curated=curated)


def test_a_game_with_numbers_and_no_pictures_has_an_index_of_no_entries():
    root, made = golden()

    magic = recognition.index(made.id, "mtg", root=root)

    assert (magic.entries, magic.printings) == (0, {})
    assert magic.unpictured
    assert riffle_core.load_index("magic", magic.data).problems == []
