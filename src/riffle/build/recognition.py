"""A game's recognition index, made from a build's printings and the private picture cache.

    recognised()            the games an index can be made for, with their numbers
    index(build_id, game)   the index of a game's printings, as the bytes of the core's file
    folder(build_id, game)  where a build keeps a game's index and its printings

An index holds one entry for each printing in each finish it is made in: what is printed on
the card, and a fingerprint of the picture of its art. Beside it, ``printings.json`` says
what a person reads to tell the printings apart, by the product id the index names each
by: its name, set code, collector number, and language, and the game's own labels, which
the game's curation names as ``label = "table.column"`` under ``[recognition.labels]``.
The two files are kept in a folder of their own, under the names the apps load them by,
so the folder is ready to be put in an app as it is. The core reads and writes the file
and decides a scan against it; it does not make fingerprints. A fingerprint is made here,
by a ``Method``: any function from a picture's bytes to a fixed number of bytes, with a
name and a version the index records, so a scan is fingerprinted the same way. No method is
proven yet, since that needs a labelled set of photographs, so the one the build ships with
is ``EXACT``, which says only whether two files are the same file. It runs the step end to
end and recognises a picture the cache holds; it does not recognise a photograph.

The numbers a scan is decided by are the game's, from curation, and are written into the
index with the method's name. The same build, cache, and method give the same bytes.
"""

import base64
from collections.abc import Callable, Mapping
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

import pyarrow as pa
import pyarrow.compute as pc
import riffle_core

import riffle.curation as curation
import riffle.pictures as pictures
from riffle.build import driver
from riffle.common import files
from riffle.common.errors import RiffleError

CATALOG = "catalog"
INDEX = "recognition.index"
PRINTINGS = "printings.json"


class Unfit(RiffleError):
    """An index cannot be made: the game declares no recognition, or the core refuses its entries."""


@dataclass(frozen=True)
class Method:
    """A way to fingerprint a picture: a function from its bytes to ``size`` bytes, written as text."""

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


EXACT = Method(
    "exact-bytes",
    "1",
    "hamming",
    32,
    lambda picture: riffle_core.fingerprint_picture("exact-bytes-1", picture).fingerprint or "",
)
"""The SHA-256 of the picture's file. Two copies of one file are alike in every bit and two
other files in about half, so it recognises the cache's own pictures and nothing else."""


@dataclass(frozen=True)
class Index:
    """A game's index: the bytes of its file, its entries, its printings, and the printings left out."""

    game: str
    model_version: str
    data: bytes
    entries: int
    unpictured: tuple[str, ...]
    """The printings whose art has no picture in the cache, which the index cannot hold."""
    printings: Mapping[str, Mapping[str, Any]] = field(default_factory=dict)
    """What a person reads of each printing the index holds, by its product id."""

    def write(self, folder: Path) -> None:
        """Keep the index and its printings in a folder, under the names the apps read."""
        files.atomic_write(folder / INDEX, self.data)
        files.write_json(folder / PRINTINGS, self.printings)


def text(fingerprint: bytes) -> str:
    """Write a fingerprint as the core reads it: base64url without padding."""
    return base64.urlsafe_b64encode(fingerprint).decode().rstrip("=")


def _bytes(fingerprint: str) -> int:
    """Return how many bytes a fingerprint written as text holds."""
    return len(base64.urlsafe_b64decode(fingerprint + "=" * (-len(fingerprint) % 4)))


def _printed_number(number: str, code: str) -> str:
    """Return a collector number without the set code a game prints before it, as FAB001 is."""
    return number[len(code) :] if code and number.upper().startswith(code.upper()) else number


def _spec(game: str, method: Method, numbers: Mapping[str, Any], release: str) -> riffle_core.IndexSpec:
    """Say what the index is built with: the game, the method, and the numbers a scan is decided by."""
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
    """Return the numbers a scan is decided by, for each game that declares recognition and has them."""
    return {
        code: game.recognition
        for code, game in curation.games(curated).items()
        if "recognition" in game.capabilities and game.recognition
    }


def folder(build_id: str, game: str, *, root: Path | None = None) -> Path:
    """Return the folder a build keeps a game's recognition index in, whether or not it is there yet."""
    return files.layout(root).builds / build_id / "recognition" / game


def _labels(table: Callable[[str], pa.Table], declared: Mapping[str, str]) -> dict[str, tuple[str, dict]]:
    """Read each of a game's labels, with the key it is read by: a printing's, or else a card's.

    Raises:
        Unfit: A label does not name a table and a column of it that holds a printing or a card.
    """
    found = {}
    for label, named in declared.items():
        name, _dot, column = named.partition(".")
        held = table(name)
        key = next((key for key in ("product_id", "item_id") if key in held.column_names), None)
        if key is None or column not in held.column_names:
            raise Unfit(f"the label {label} names {named}, which is no column of a printing or a card")
        found[label] = (key, dict(zip(held[key].to_pylist(), held[column].to_pylist(), strict=True)))
    return found


def index(
    build_id: str,
    game: str,
    *,
    method: Method = EXACT,
    root: Path | None = None,
    curated: Path | None = None,
) -> Index:
    """Make a game's recognition index from a build's printings and the picture cache.

    Args:
        build_id: The build whose catalog the printings are read from.
        game: The game.
        method: How a picture is fingerprinted.
        root: The data directory, which holds the build and the cache; the one in use when not given.
        curated: The curation folder; the checkout's own when not given.

    Raises:
        Unfit: The game declares no recognition, or the method gives a fingerprint of another size.
    """
    numbers = recognised(curated).get(game)
    if numbers is None:
        raise Unfit(f"{game} declares no recognition, or no numbers to decide a scan by")

    def table(name: str) -> pa.Table:
        held = driver.read(build_id, CATALOG, name, root=root)
        return held.filter(pc.equal(held["game_id"], game))

    def rows(name: str) -> list[dict[str, Any]]:
        return table(name).to_pylist()

    codes = {row["set_id"]: row["code"] for row in rows("sets")}
    sets = {row["product_id"]: codes.get(row["set_id"], "") for row in rows("products")}
    names = {row["item_id"]: row["name"] for row in rows("items")}
    labels = _labels(table, numbers.get("labels", {}))
    made: dict[str, str] = {}
    entries, unpictured = [], []
    printings: dict[str, dict[str, Any]] = {}
    for row in sorted(rows("printings"), key=lambda row: row["product_id"]):
        art = row["illustration_id"]
        held = pictures.path(art, game, root=root) if art else None
        if held is None or not held.exists():
            unpictured.append(row["product_id"])
        else:
            if art not in made:
                fingerprint = method.fingerprint(held.read_bytes())
                if _bytes(fingerprint) != method.size:
                    raise Unfit(f"{method.model_version} gave {_bytes(fingerprint)} bytes, not {method.size}")
                made[art] = fingerprint
            code = sets[row["product_id"]]
            printings[row["product_id"]] = {
                "name": names.get(row["item_id"]),
                "set_code": code,
                "collector_number": _printed_number(row["collector_number"], code) or None,
                "language": row["lang"],
            } | {label: values.get(row[key]) for label, (key, values) in labels.items()}
            entries += [
                riffle_core.IndexEntry(
                    row["product_id"],
                    art,
                    finish,
                    code or None,
                    _printed_number(row["collector_number"], code) or None,
                    row["lang"],
                    made[art],
                )
                for finish in sorted(row["finishes"])
            ]
    built = riffle_core.build_index(_spec(game, method, numbers, build_id), entries)
    if built.problems:
        raise Unfit(
            f"the core would not write {game}'s index: {', '.join(each.code for each in built.problems)}"
        )
    return Index(game, method.model_version, bytes(built.bytes), len(entries), tuple(unpictured), printings)
