"""Recognition indexes, from the two days' builds and pictures from a made-up server."""

import hashlib
import io
import json
import shutil
from datetime import timedelta
from functools import cache
from pathlib import Path

import httpx
import pytest
import riffle_core
from PIL import Image, ImageDraw

from riffle import build, pictures
from riffle.build import Build, identity, recognition
from riffle.build.recognition import CARD, EXACT, Method, Unfit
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


def drawn(url: str) -> Image.Image:
    """Draw a card for each address from its digest: a frame, art, and lines of text."""
    seed = hashlib.sha256(url.encode()).digest()
    card = Image.new("RGB", (126, 176), tuple(seed[:3]))
    draw = ImageDraw.Draw(card)
    draw.rectangle((10, 24, 115, 100), fill=tuple(seed[3:6]))
    for at in range(4):
        left, top = 12 + seed[6 + at] % 70, 26 + seed[10 + at] % 50
        draw.ellipse(
            (left, top, left + 18 + seed[14 + at] % 24, top + 14 + seed[18 + at] % 20),
            fill=tuple(seed[22 + at * 2 : 25 + at * 2]),
        )
    for line in range(4):
        draw.rectangle(
            (12, 110 + line * 14, 20 + seed[line] % 90, 116 + line * 14),
            fill=(20, 20, 20),
        )
    return card


def encoded(card: Image.Image, kind: str = "PNG") -> bytes:
    """Write a drawn card as a picture's file."""
    held = io.BytesIO()
    card.save(held, kind)
    return held.getvalue()


def picture(url: str) -> bytes:
    """Make a picture of its own for each address, as a PNG file."""
    return encoded(drawn(url))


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
        client=lambda each: Client(
            each.hosts, transport=httpx.MockTransport(site), clock=clock
        ),
    )
    assert len(done.kept) == len(wanted)
    return root, made


@cache
def loaded() -> recognition.Index:
    """Make the index by the file's own bytes.

    A scan of a cached picture matches them exactly.
    """
    root, made = cached()
    made_index = recognition.index(made.id, GAME, root=root, method=EXACT)
    riffle_core.load_index(GAME, made_index.data)
    return made_index


def product(printed: str, edition: str, art: str = "none") -> str:
    return identity.derive("fab_printing", f"{printed}:{edition}:{art}")


def cached_picture(printed: str, art: str = "none") -> Path:
    root, _made = cached()
    return pictures.path(
        identity.derive("fab_illustration", f"{printed}:{art}"), GAME, root=root
    )


def scan(printed: str, art: str = "none"):
    """Scan a cached picture of art, with the text a reader would find on the card."""
    held = cached_picture(printed, art)
    settings = riffle_core.ScanSettings(riffle_core.ScanMode.Ask, None, None, 5)
    signals = riffle_core.Signals(printed[:3], printed[3:], "en")
    loaded()
    return riffle_core.recognize(
        GAME, EXACT.fingerprint(held.read_bytes()), signals, settings
    )


def test_the_index_says_what_made_it_and_holds_a_finish_of_each_pictured_printing():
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

    assert (
        recognition.index(made.id, GAME, root=root, method=EXACT).data == loaded().data
    )


def test_a_printing_without_a_picture_is_left_out_and_named():
    root, made = cached()
    held = cached_picture("TST020", "extended_art")
    kept = held.read_bytes()
    held.unlink()
    try:
        made_index = recognition.index(made.id, GAME, root=root, method=EXACT)
    finally:
        held.write_bytes(kept)

    assert made_index.unpictured == (product("TST020", "first", "extended_art"),)
    assert made_index.entries == loaded().entries - 1


def test_a_method_is_any_function_from_a_picture_to_its_stated_size():
    root, made = cached()
    halved = Method(
        "first-half",
        "1",
        "hamming",
        16,
        lambda body: recognition.text(hashlib.sha256(body).digest()[:16]),
    )
    wrong = Method(
        "wrong-size",
        "1",
        "hamming",
        16,
        lambda body: recognition.text(hashlib.sha256(body).digest()),
    )

    assert (
        recognition.index(made.id, GAME, root=root, method=halved).model_version
        == "first-half-1"
    )
    with pytest.raises(Unfit, match="32 bytes, not 16"):
        recognition.index(made.id, GAME, root=root, method=wrong)


def test_a_game_that_declares_no_recognition_is_refused():
    root, made = cached()

    with pytest.raises(Unfit, match="swl declares no recognition"):
        recognition.index(made.id, "swl", root=root)


def test_each_indexed_printing_is_named_by_what_a_person_reads_to_tell_it_apart(
    tmp_path,
):
    root, made = cached()
    wing = product("TST020", "first", "extended_art")
    catalog = build.read(made.id, "catalog", "printings", root=root).to_pylist()

    loaded().write(tmp_path)

    written = json.loads((tmp_path / "printings.json").read_text(encoding="utf-8"))
    assert written[wing] == {
        "item_id": next(row["item_id"] for row in catalog if row["product_id"] == wing),
        "name": "Gilded Wing",
        "set_code": "TST",
        "collector_number": "020",
        "language": "en",
        "card_id": "TST020",
        "edition": "first",
        "art_variation": "extended_art",
        "pitch": 2,
    }
    assert written[product("TST001", "alpha")]["edition"] == "alpha"
    assert written and not set(written) & set(loaded().unpictured)


def test_the_index_and_printings_share_a_folder_under_the_names_the_apps_read(
    tmp_path,
):
    _root, made = cached()

    loaded().write(recognition.folder(made.id, GAME, root=tmp_path))

    held = recognition.folder(made.id, GAME, root=tmp_path)
    assert sorted(path.name for path in held.iterdir()) == [
        "printings.json",
        "recognition.index",
    ]
    assert (held / "recognition.index").read_bytes() == loaded().data
    read = riffle_core.read_printings(
        GAME, (held / "printings.json").read_text(encoding="utf-8")
    )
    assert read.problems == []
    assert [each.product_id for each in read.printings] == [
        each.product_id for each in loaded().printings
    ]


def test_a_label_that_names_no_column_of_a_printing_or_a_card_is_refused(tmp_path):
    root, made = cached()
    curated = tmp_path / "curation"
    shutil.copytree(CURATION, curated)
    game = curated / "games" / "fab.toml"
    game.write_text(
        game.read_text(encoding="utf-8").replace("fab_cards.pitch", "sets.pitch"),
        encoding="utf-8",
    )

    with pytest.raises(Unfit, match=r"the label pitch names sets\.pitch"):
        recognition.index(made.id, GAME, root=root, curated=curated)


def test_a_label_that_is_no_field_of_a_printing_is_refused(tmp_path):
    root, made = cached()
    curated = tmp_path / "curation"
    shutil.copytree(CURATION, curated)
    game = curated / "games" / "fab.toml"
    game.write_text(
        game.read_text(encoding="utf-8").replace("pitch = ", "colour = "),
        encoding="utf-8",
    )

    with pytest.raises(Unfit, match="the label colour is no field of a printing"):
        recognition.index(made.id, GAME, root=root, curated=curated)


def test_a_game_with_numbers_and_no_pictures_has_an_index_of_no_entries():
    root, made = golden()

    magic = recognition.index(made.id, "mtg", root=root)

    assert (magic.entries, magic.printings) == (0, ())
    assert magic.unpictured
    assert riffle_core.load_index("magic", magic.data).problems == []


def test_a_magic_printing_is_named_by_its_frame_border_and_promo():
    golden_root, made = golden()
    root = copied(golden_root, "riffle-magic-")
    catalog = build.read(made.id, "catalog", "printings", root=root).to_pylist()
    pictured = next(
        row for row in catalog if row["game_id"] == "mtg" and row["illustration_id"]
    )
    held = pictures.path(pictured["illustration_id"], "mtg", root=root)
    held.parent.mkdir(parents=True, exist_ok=True)
    held.write_bytes(picture(pictured["product_id"]))
    labels = build.read(made.id, "catalog", "mtg_printings", root=root).to_pylist()
    labelled = next(
        row for row in labels if row["product_id"] == pictured["product_id"]
    )

    magic = recognition.index(made.id, "mtg", root=root, method=EXACT)

    named = next(
        each for each in magic.printings if each.product_id == pictured["product_id"]
    )
    assert (
        named.printing.frame,
        named.printing.border,
        named.printing.promo,
    ) == (labelled["frame"], labelled["border"], labelled["promo"])
    assert named.printing.card_id is None


@cache
def by_card() -> recognition.Index:
    root, made = cached()
    made_index = recognition.index(made.id, GAME, root=root, method=CARD)
    riffle_core.load_index("fab-card", made_index.data)
    return made_index


def test_card_dct256_1_reads_a_picture_s_pixels_and_not_its_file():
    card = drawn("https://images.example/card.png")

    assert CARD.fingerprint(encoded(card)) == CARD.fingerprint(encoded(card, "BMP"))
    assert EXACT.fingerprint(encoded(card)) != EXACT.fingerprint(encoded(card, "BMP"))


def test_an_index_made_by_card_dct256_1_holds_the_same_entries_by_the_portable_method():
    info = riffle_core.load_index("recorded-card", by_card().data)

    assert info.problems == []
    assert (info.model_version, info.metric, info.fingerprint_bytes) == (
        "card-dct256-1",
        "hamming",
        32,
    )
    assert (info.entries, by_card().printings) == (loaded().entries, loaded().printings)


def test_a_photo_of_a_card_on_a_table_is_recognised_by_a_card_dct256_1_index():
    by_card()
    card = (
        Image.open(cached_picture("TST020", "extended_art"))
        .convert("RGBA")
        .resize((189, 264))
    )
    photograph = Image.new("RGBA", (400, 480), (90, 110, 90, 255))
    photograph.paste(card, (100, 120))
    corners = [
        riffle_core.Corner(x, y)
        for x, y in ((100, 120), (289, 120), (289, 384), (100, 384))
    ]
    reading = riffle_core.read_card(
        "fab-card", riffle_core.CardPicture(400, 480, photograph.tobytes(), corners), []
    )
    settings = riffle_core.ScanSettings(riffle_core.ScanMode.Ask, None, None, 5)

    found = riffle_core.recognize(
        "fab-card", reading.fingerprint, reading.signals, settings
    )

    assert found.outcome == riffle_core.Outcome.Accept
    assert found.product_id == product("TST020", "first", "extended_art")
    assert found.model_version == "card-dct256-1"


def test_a_game_s_curation_names_its_index_method_and_both_name_card_dct256_1(
    monkeypatch,
):
    root, made = cached()
    numbers = recognition.recognised()[GAME]

    def named(method: str) -> None:
        monkeypatch.setattr(
            recognition,
            "recognised",
            lambda curated=None: {GAME: numbers | {"method": method}},
        )

    assert {
        game: each["method"] for game, each in recognition.recognised().items()
    } == {
        "mtg": "card-dct256-1",
        "fab": "card-dct256-1",
    }
    assert recognition.index(made.id, GAME, root=root).data == by_card().data
    named("vision-featureprint2-int8-1")
    with pytest.raises(Unfit, match="names the method vision-featureprint2-int8-1"):
        recognition.index(made.id, GAME, root=root)


def test_a_cached_picture_that_cannot_be_decoded_is_refused_by_its_name():
    root, made = cached()
    held = cached_picture("TST020", "extended_art")
    kept = held.read_bytes()
    held.write_bytes(kept[:40])
    try:
        with pytest.raises(
            Unfit, match=f"card-dct256-1 cannot fingerprint .*{held.name}"
        ):
            recognition.index(made.id, GAME, root=root, method=CARD)
    finally:
        held.write_bytes(kept)
