"""Hand-made lists for the list analyses' tests, and one run on the golden build."""

import csv
import random
from collections import Counter
from collections.abc import Mapping, Sequence
from pathlib import Path

from riffle.analysis import run_record, running
from riffle.lists import Card, Kept, Line
from tests.build import catalog, support

NAMES = [f"Card {n}" for n in range(30)]
IZZET = {
    "Volcanic Island": 4,
    "Island": 9,
    "Mountain": 7,
    "Delver of Secrets // Insectile Aberration": 4,
    "Brainstorm": 4,
    "Ponder": 4,
    "Preordain": 4,
    "Lightning Bolt": 4,
    "Counterspell": 4,
    "Fire // Ice": 4,
    "Krenko's Command": 4,
    "Bonecrusher Giant // Stomp": 4,
    "Akki Lavarunner // Tok-Tok, Volcano Born": 4,
}
"""A 60-card blue and red list of the golden catalog's cards: 20 lands, 40 spells."""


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


def released() -> dict[str, Card]:
    """Return the golden catalog's Magic cards as a release gives them, by name.

    Each card is read from its first printing, which gives its type and cost; a card
    with faces and no cost of its own is costed by its first face.
    """
    found: dict[str, Card] = {}
    for printing in catalog.cards(catalog.SECOND):
        faces = printing.get("card_faces") or [{}]
        cost = printing.get("mana_cost", faces[0].get("mana_cost"))
        found.setdefault(
            printing["name"],
            Card(
                printing["name"],
                printing["name"],
                {"type": printing.get("type_line"), "mana_cost": cost},
                {"produced_mana": printing.get("produced_mana")},
            ),
        )
    return found


def izzet() -> Kept:
    """Return the 60-card blue and red list, read against the golden catalog's cards."""
    return kept("izzet", IZZET, format="legacy", cards=released())


def commander_izzet() -> Kept:
    """Return a 99-card blue and red Commander list: 37 lands, Sol Ring, 61 spells.

    Every card but the basics is held once; past the golden catalog's spells, the
    spells are named for their place and cost as those spells do, in turn.
    """
    cards = released()
    main = {"Volcanic Island": 1, "Island": 18, "Mountain": 18, "Sol Ring": 1}
    spells = [name for name in IZZET if not name.endswith(("Island", "Mountain"))]
    for n in range(61):
        like = cards[spells[n % len(spells)]]
        name = like.name if n < len(spells) else f"{like.name} {n}"
        cards[name] = Card(name, name, like.fields, like.extra)
        main[name] = 1
    return kept("commander izzet", main, cards=cards)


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


def izzet_note(folder: Path) -> None:
    """Write the 60-card blue and red list as a list note the owner keeps."""
    lines = "\n".join(f"{copies} {name}" for name, copies in IZZET.items())
    note(folder, "izzet", lines, format="legacy")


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
