"""What the build tests share.

They share a recorded bulk file, the two days' datasets built once, and a small project.
"""

import atexit
import json
import shutil
import tempfile
from datetime import datetime, timedelta
from functools import cache
from pathlib import Path
from typing import Any

import pytest

from riffle import build
from riffle.build import Build, identity, players
from riffle.captures import places
from riffle.captures.collecting import Collected
from riffle.captures.writing import COLLECTOR, Writer
from riffle.common import files
from tests.build import catalog
from tests.providers import test_scryfall
from tests.providers.support import NOW, Site
from tests.unit.captures.support import Clock, collect, fetched

FIXTURES = Path(__file__).parents[1] / "fixtures" / "build"
RECORDED = (
    FIXTURES / "becc762a4f94b511eb4234afbe6e9ae925c20d16f1f7def824eaa71b9089247b.json"
)
"""A bulk file trimmed by hand to ten printings of seven cards, named by its SHA-256."""
KEY = FIXTURES / "legality-key.toml"
SERVED = "https://data.scryfall.io/default-cards/default-cards-20261202100518.json"


def printings(path: Path = RECORDED) -> list[dict]:
    """Read the printings of a bulk file."""
    return json.loads(path.read_bytes())


def bulk(cards: list[dict]) -> bytes:
    """Write printings as a bulk file, one to a line."""
    return ("[\n" + ",\n".join(json.dumps(card) for card in cards) + "\n]\n").encode()


def kept(
    root: Path, body: bytes | None = None, clock: Clock | None = None, **entry
) -> Collected:
    """Put a bulk file through the collect loop and the capture writer.

    The file is the recorded one unless one is given.
    """
    described = {"download_uri": SERVED, "jsonl_download_uri": None} | entry
    address = described["jsonl_download_uri"] or described["download_uri"]
    pages = {
        test_scryfall.INDEX_URL: test_scryfall.index(**described),
        address: RECORDED.read_bytes() if body is None else body,
    }
    return collect("scryfall", Site(pages), root, clock)


PROJECT = FIXTURES / "project"
"""A two-dataset dbt project the driver's tests run instead of the package's own."""
LIST = "https://lists.example/prices"
CATALOG = "catalog"


def scratch(prefix: str) -> Path:
    """Make a folder that lasts as long as the test run does."""
    made = Path(tempfile.mkdtemp(prefix=prefix))
    atexit.register(shutil.rmtree, made, ignore_errors=True)
    return made


def copied(root: Path, prefix: str = "riffle-copied-") -> Path:
    """Copy a data directory, links and all.

    A test can then build on the copy without changing the original.
    """
    made = scratch(prefix)
    shutil.copytree(root, made, symlinks=True, dirs_exist_ok=True)
    return made


PSEUDONYM_KEY = "a key for the tests only"


@cache
def golden() -> tuple[Path, Build]:
    """Build the public datasets from the two days' store once a test run.

    A test changes nothing.
    """
    root = copied(catalog.STORE, "riffle-golden-")
    with pytest.MonkeyPatch.context() as patched:
        patched.setenv(players.KEY, PSEUDONYM_KEY)
        return root, build.build(root=root, clock=lambda: NOW)


@cache
def owned() -> tuple[Path, Build]:
    """Build the private dataset over the two days' public datasets, once a test run."""
    root = copied(golden()[0], "riffle-owned-")
    with pytest.MonkeyPatch.context() as patched:
        patched.setenv(players.KEY, PSEUDONYM_KEY)
        return root, build.build(
            [build.PRIVATE], root=root, clock=lambda: NOW + timedelta(minutes=1)
        )


def table(
    root: Path, dataset: str, kept: str, which: str = build.CURRENT, **having: Any
) -> list[dict[str, Any]]:
    """Read the rows of one table of a dataset that have the values given."""
    held = build.read(which, dataset, kept, root=root).to_pylist()
    return [
        row
        for row in held
        if all(row[column] == value for column, value in having.items())
    ]


@cache
def recorded() -> tuple[Path, Build]:
    """Build the catalog from the recorded bulk file, once a test run."""
    root = scratch("riffle-recorded-")
    kept(root)
    return root, build.build(root=root, clock=lambda: NOW)


def rows(
    root: Path, kept: str, which: str = build.CURRENT, **having: Any
) -> list[dict[str, Any]]:
    """Read the rows of one of the catalog's tables that have the values given."""
    return table(root, CATALOG, kept, which, **having)


def one(
    root: Path, kept: str, which: str = build.CURRENT, **having: Any
) -> dict[str, Any]:
    """Read the one row of one of the catalog's tables that has the values given."""
    (found,) = rows(root, kept, which, **having)
    return found


def printing(key: str) -> str:
    """Return the Riffle id of one of the two days' printings, by name.

    The name is the one its made-up id is derived from.
    """
    return identity.derive("scryfall", catalog.uid(f"printing/{key}"))


def item(name: str) -> str:
    """Return the Riffle id of one of the two days' cards, by name.

    The name is the one its made-up id is derived from.
    """
    return identity.derive("scryfall_oracle", catalog.uid(f"oracle/{name}"))


def listed(root: Path, at: datetime, rows: list[dict[str, Any]]) -> None:
    """Keep a capture of the small project's one feed."""
    body = json.dumps({"prices": rows}).encode()
    with Writer(files.layout(root), "example", places.PUBLIC, COLLECTOR) as writer:
        writer.exchange("prices", fetched(LIST, body, at), at, at)


def priced(root: Path, at: datetime, key: str = "cents", **prices: Any) -> None:
    """Keep a capture of each name's price.

    The price is under the key the feed's shape uses for one.
    """
    listed(root, at, [{"name": name, key: price} for name, price in prices.items()])
