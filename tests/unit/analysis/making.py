"""Hand-made lists for the list analyses' tests, and one run on the golden build."""

import csv
import random
from collections import Counter
from collections.abc import Mapping, Sequence
from pathlib import Path

from riffle.analysis import run_record, running
from riffle.lists import Card, Kept, Line
from tests.build import support

NAMES = [f"Card {n}" for n in range(30)]


def card(
    name: str,
    kind: str = "Instant",
    mana_value: float = 1.0,
    identity: Sequence[str] = (),
) -> Card:
    """Make a card the release knows."""
    return Card(
        name,
        name,
        {"type": kind, "mana_value": mana_value, "color_identity": list(identity)},
    )


def kept(
    name: str,
    main: Mapping[str, int],
    *,
    commander: Sequence[Card] = (),
    sideboard: Mapping[str, int] | None = None,
    format: str | None = "commander",
    cards: Mapping[str, Card] | None = None,
) -> Kept:
    """Make a list of so many of each card.

    A card in ``cards`` is known to the release and the rest are not.
    """
    known = cards or {}

    def lines(section: str, zone: Mapping[str, int]) -> list[Line]:
        return [
            Line(section, n, each, None, None, known.get(each))
            for each, n in zone.items()
        ]

    return Kept(
        name,
        name,
        "mtg",
        format,
        (
            *(
                Line("commander", 1, each.name, each.item_id, None, each)
                for each in commander
            ),
            *lines("main", main),
            *lines("sideboard", sideboard or {}),
        ),
    )


def zone(rng: random.Random) -> Counter[str]:
    """Draw a zone of up to six cards, up to three copies each."""
    return Counter(
        {each: rng.randint(1, 3) for each in rng.sample(NAMES[:10], rng.randint(0, 6))}
    )


def note(folder: Path, name: str, body: str, format: str = "commander") -> None:
    """Write a list note the way the owner keeps one."""
    folder.mkdir(parents=True, exist_ok=True)
    (folder / f"{name}.md").write_text(
        f"---\ngame: mtg\nformat: {format}\n---\n\n## Import\n\n```\n{body}\n```\n",
        encoding="utf-8",
    )


def perform(
    name: str,
    folder: Path,
    out: Path,
    parameters: Mapping[str, str] | None = None,
    names: Sequence[str] = (),
) -> running.Performed:
    """Run an analysis on a folder's list notes against the golden build.

    Check its run record.
    """
    root, _built = support.owned()
    done = running.perform(
        name,
        root=root,
        source=str(folder),
        names=names,
        parameters=parameters,
        seed=7,
        out=out,
    )
    assert run_record.verify(done.folder, done.run_id) == []
    return done


def table(done: running.Performed, name: str) -> list[dict[str, str]]:
    """Read one of a run's tables as written, a row a mapping of column to cell."""
    with (done.folder / "tables" / f"{name}.csv").open(encoding="utf-8") as held:
        return list(csv.DictReader(held))
