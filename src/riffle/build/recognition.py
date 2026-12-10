"""A game's recognition index, made from a build's printings and the private pictures.

    recognised()
        the games an index can be made for, with their numbers
    index(build_id, game)
        the index of a game's printings, as the bytes of the core's file
    folder(build_id, game)
        where a build keeps a game's index and its printings

An index holds one entry for each printing in each finish it is made in: what is printed
on the card, and a fingerprint of the picture of its art. Beside it, ``printings.json``
says what a person reads to tell the printings apart, by the product id the index
names each by: its item, name, set code, collector number, and language, and the fields
only some games print, ``LABELS``, each read from the catalog column the game's
curation names as ``label = "table.column"`` under ``[recognition.labels]``. The two
files are kept in a folder of their own, under the names the apps load them by, so the
folder is ready to be put in an app as it is. The core writes both files, reads them,
and decides a scan against them.

A fingerprint is made by a ``Method``: any function from a picture's file to a fixed
number of bytes, with a name and a version the index records, so a scan is fingerprinted
the same way. Two are made here, through the core:

- ``EXACT``, ``exact-bytes-1``: the SHA-256 of the file. It recognises a picture the
  cache holds and no photograph.
- ``CARD``, ``card-dct256-1``: a perceptual hash of the card, from the picture's pixels
  and the card's four corners. The cache holds flat scans of cards alone, so the corners
  are the picture's own. The core makes the same bytes on every platform, so its index
  serves the iPhone, Android, and the web.

A game's curation names its method under ``[recognition] method``; a game that names
none is made by ``DEFAULT``. Neither is proven on labelled photographs yet. The numbers
a scan is decided by are the game's, from curation, and are written into the index with
the method's name. The same build, cache, and method give the same bytes.
"""

import base64
import io
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import pyarrow as pa
import pyarrow.compute as pc
import riffle_core
from PIL import Image, ImageOps

import riffle.curation as curation
import riffle.pictures as pictures
from riffle.build import driver
from riffle.common import files
from riffle.common.errors import RiffleError

CATALOG = "catalog"
INDEX = "recognition.index"
PRINTINGS = "printings.json"

# The fields of the core's printing that a game's curation may read from its catalog.
LABELS = (
    "card_id",
    "edition",
    "art_variation",
    "pitch",
    "frame",
    "border",
    "promo",
)


class Unfit(RiffleError):
    """An index cannot be made.

    Either no recognition is declared, a picture is unread, or the core refuses entries.
    """


@dataclass(frozen=True)
class Method:
    """A way to fingerprint a picture: its bytes to ``size`` bytes, written as text."""

    name: str
    version: str
    metric: str
    """How two fingerprints are compared: ``hamming``, bit by bit, or ``cosine``."""
    size: int
    fingerprint: Callable[[bytes], str]
    """The picture's fingerprint as the core reads it: base64url without padding."""

    @property
    def model_version(self) -> str:
        """Return the name an index records the method by."""
        return f"{self.name}-{self.version}"


def _card(picture: bytes) -> str:
    """Fingerprint the card a picture shows alone, as a flat scan does.

    The picture's own corners are taken as the card's.

    Raises:
        Unfit: The picture cannot be decoded.
    """
    try:
        with Image.open(io.BytesIO(picture)) as opened:
            pixels = ImageOps.exif_transpose(opened).convert("RGBA")
    except OSError as error:
        raise Unfit(f"it cannot be decoded: {error}") from error
    width, height = pixels.size
    corners = [
        riffle_core.Corner(x, y)
        for x, y in ((0, 0), (width, 0), (width, height), (0, height))
    ]
    card = riffle_core.CardPicture(width, height, pixels.tobytes(), corners)
    return riffle_core.fingerprint_card("card-dct256-1", card).fingerprint or ""


EXACT = Method(
    "exact-bytes",
    "1",
    "hamming",
    32,
    lambda picture: (
        riffle_core.fingerprint_picture("exact-bytes-1", picture).fingerprint or ""
    ),
)
"""The SHA-256 of the picture's file. Two copies of one file are alike in every bit and
two other files in about half, so it recognises the cache's own pictures and nothing
else."""

CARD = Method("card-dct256", "1", "hamming", 32, _card)
"""The core's perceptual hash of the card: 256 bits of the low frequencies of its
discrete cosine transform, seen straight on. Every platform makes the same bits, and a
photograph of a card is near its picture's, so it recognises a photograph of a card the
index holds."""

METHODS = {each.model_version: each for each in (EXACT, CARD)}

# The method of a game whose curation names none.
DEFAULT = EXACT


@dataclass(frozen=True)
class Index:
    """A game's index: its file's bytes, entries, printings, and printings left out."""

    game: str
    model_version: str
    data: bytes
    entries: int
    unpictured: tuple[str, ...]
    """The printings whose art has no cached picture, which the index cannot hold."""
    printings: tuple[riffle_core.ProductPrinting, ...] = ()
    """What a person reads of each printing the index holds, by product id."""

    def write(self, folder: Path) -> None:
        """Keep the index and its printings in a folder, under the names apps read."""
        files.atomic_write(folder / INDEX, self.data)
        files.atomic_write(
            folder / PRINTINGS, riffle_core.printings_file(self.printings).text
        )


def text(fingerprint: bytes) -> str:
    """Write a fingerprint as the core reads it: base64url without padding."""
    return base64.urlsafe_b64encode(fingerprint).decode().rstrip("=")


def _bytes(fingerprint: str) -> int:
    """Return how many bytes a fingerprint written as text holds."""
    return len(base64.urlsafe_b64decode(fingerprint + "=" * (-len(fingerprint) % 4)))


def _printed_number(number: str, code: str) -> str:
    """Return a collector number without the set code a game prints before it.

    FAB001 is such a number.
    """
    return (
        number[len(code) :]
        if code and number.upper().startswith(code.upper())
        else number
    )


def _fingerprint(method: Method, picture: Path) -> str:
    """Fingerprint a cached picture by a method, at the size the method states.

    Raises:
        Unfit: The method cannot fingerprint the picture, or gives a fingerprint of
            another size.
    """
    try:
        fingerprint = method.fingerprint(picture.read_bytes())
    except Unfit as error:
        raise Unfit(
            f"{method.model_version} cannot fingerprint {picture}: {error}"
        ) from error
    if _bytes(fingerprint) != method.size:
        raise Unfit(
            f"{method.model_version} gave {_bytes(fingerprint)} bytes, not "
            f"{method.size}"
        )
    return fingerprint


def _method(game: str, numbers: Mapping[str, Any]) -> Method:
    """Return the method a game's curation names, or the default when it names none.

    Raises:
        Unfit: The curation names a method the platform does not make.
    """
    named = numbers.get("method", DEFAULT.model_version)
    if named not in METHODS:
        raise Unfit(
            f"{game}'s curation names the method {named}, which the platform does not "
            "make"
        )
    return METHODS[named]


def _spec(
    game: str, method: Method, numbers: Mapping[str, Any], release: str
) -> riffle_core.IndexSpec:
    """Say what the index is built with.

    That is the game, the method, and the numbers a scan is decided by.
    """
    return riffle_core.IndexSpec(
        game,
        release,
        method.model_version,
        method.metric,
        method.size,
        numbers["threshold"],
        numbers["margin"],
        numbers["picture_weight"],
        numbers["code_weight"],
        numbers["number_weight"],
        numbers["language_weight"],
        numbers["code_vetoes"],
    )


def recognised(curated: Path | None = None) -> dict[str, Mapping[str, Any]]:
    """Return the numbers a scan is decided by, by game.

    A game is there when it declares recognition and has them.
    """
    return {
        code: game.recognition
        for code, game in curation.games(curated).items()
        if "recognition" in game.capabilities and game.recognition
    }


def folder(build_id: str, game: str, *, root: Path | None = None) -> Path:
    """Return the folder a build keeps a game's recognition index in.

    The index need not be there yet.
    """
    return files.layout(root).builds / build_id / "recognition" / game


def _labels(
    table: Callable[[str], pa.Table], declared: Mapping[str, str]
) -> dict[str, tuple[str, dict[Any, Any]]]:
    """Read a game's labels, each with its lookup key: a printing's, or else a card's.

    Raises:
        Unfit: A label is not one of ``LABELS``, or does not name a table and a
            column of it that holds a printing or a card.
    """
    found = {}
    for label, named in declared.items():
        if label not in LABELS:
            raise Unfit(
                f"the label {label} is no field of a printing; a label is one of "
                f"{', '.join(LABELS)}"
            )
        name, _dot, column = named.partition(".")
        held = table(name)
        key = next(
            (key for key in ("product_id", "item_id") if key in held.column_names), None
        )
        if key is None or column not in held.column_names:
            raise Unfit(
                f"the label {label} names {named}, which is no column of a printing or "
                "a card"
            )
        found[label] = (
            key,
            dict(zip(held[key].to_pylist(), held[column].to_pylist(), strict=True)),
        )
    return found


def index(
    build_id: str,
    game: str,
    *,
    method: Method | None = None,
    root: Path | None = None,
    curated: Path | None = None,
) -> Index:
    """Make a game's recognition index from a build's printings and the picture cache.

    Args:
        build_id: The build whose catalog the printings are read from.
        game: The game.
        method: How a picture is fingerprinted; the one the game's curation names when
            not given.
        root: The data directory, which holds the build and the cache; the one in use
            when not given.
        curated: The curation folder; the checkout's own when not given.

    Raises:
        Unfit: The game declares no recognition, its curation names a method the
            platform does not make, or the method cannot fingerprint a picture at its
            stated size.
    """
    numbers = recognised(curated).get(game)
    if numbers is None:
        raise Unfit(
            f"{game} declares no recognition, or no numbers to decide a scan by"
        )
    chosen = method or _method(game, numbers)

    def table(name: str) -> pa.Table:
        held = driver.read(build_id, CATALOG, name, root=root)
        return held.filter(pc.equal(held["game_id"], game))

    def rows(name: str) -> list[dict[str, Any]]:
        found: list[dict[str, Any]] = table(name).to_pylist()
        return found

    codes = {row["set_id"]: row["code"] for row in rows("sets")}
    sets = {row["product_id"]: codes.get(row["set_id"], "") for row in rows("products")}
    names = {row["item_id"]: row["name"] for row in rows("items")}
    labels = _labels(table, numbers.get("labels", {}))
    made: dict[str, str] = {}
    entries, unpictured = [], []
    printings = []
    for row in sorted(rows("printings"), key=lambda row: row["product_id"]):
        art = row["illustration_id"]
        held = pictures.path(art, game, root=root) if art else None
        if held is None or not held.exists():
            unpictured.append(row["product_id"])
        else:
            if art not in made:
                made[art] = _fingerprint(chosen, held)
            code = sets[row["product_id"]]
            number = _printed_number(row["collector_number"], code) or None
            # Every label is given, as none where the game's curation names no column.
            read = dict.fromkeys(LABELS) | {
                label: values.get(row[key]) for label, (key, values) in labels.items()
            }
            printing = riffle_core.Printing(
                game=game,
                name=names[row["item_id"]],
                set_code=code,
                collector_number=number,
                language=row["lang"],
                **read,
            )
            printings.append(
                riffle_core.ProductPrinting(row["product_id"], row["item_id"], printing)
            )
            entries += [
                riffle_core.IndexEntry(
                    row["product_id"],
                    art,
                    finish,
                    code or None,
                    number,
                    row["lang"],
                    made[art],
                )
                for finish in sorted(row["finishes"])
            ]
    built = riffle_core.build_index(_spec(game, chosen, numbers, build_id), entries)
    if built.problems:
        raise Unfit(
            f"the core would not write {game}'s index: "
            f"{', '.join(each.code for each in built.problems)}"
        )
    return Index(
        game,
        chosen.model_version,
        bytes(built.bytes),
        len(entries),
        tuple(unpictured),
        tuple(printings),
    )
