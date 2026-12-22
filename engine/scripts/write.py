"""Write each game's behaviours, scenarios, catalog fixture, and README coverage table.

All of them are written from the tables.

Run it from the repository's root: `python3 engine/scripts/write.py`. Every file it
wrote before is replaced, so a card or a scenario taken out of a table is taken out of
the repository.
"""

import hashlib
import json
import pathlib
import re

import basics
import casting
import combat
import coverage
import fab
import hardest
import keywords
import language
import later
import multiplayer
import permanents
import primitives
import proof

TABLES = [
    proof,
    language,
    combat,
    permanents,
    keywords,
    later,
    multiplayer,
    casting,
    basics,
    primitives,
    hardest,
]
ROOT = pathlib.Path(__file__).resolve().parents[2]
README = ROOT / "engine/README.md"
MARKS = ("<!-- coverage: start -->", "<!-- coverage: end -->")
FAB_MARKS = ("<!-- fab coverage: start -->", "<!-- fab coverage: end -->")
LANGUAGE = "0.5.0"
CATALOG = {"dataset": "catalog", "version": "fixture.2"}
COLOURS = "WUBRG"
VALUES = [
    "name",
    "traits",
    "cost",
    "colours",
    "metatypes",
    "supertypes",
    "types",
    "subtypes",
    "power",
    "toughness",
    "loyalty",
    "defense",
    "pitch",
    "life",
    "intellect",
    "abilities",
    "back",
    "back_kind",
]
NAMED = {
    "card",
    "name",
    "cast",
    "activate",
    "play",
    "attached_to",
    "commander",
    "creature",
    "from",
    "to",
    "hero",
    "turn_face_up",
}


def slug(name):
    """Make an item's id from its name."""
    return re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-")


def dump(path, value):
    """Write a value as indented JSON."""
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n")


def mana_value(cost):
    """Count a mana cost's value, each symbol that is not a number as one."""
    symbols = re.findall(r"\{([^}]+)\}", cost or "")
    return sum(int(symbol) if symbol.isdigit() else 1 for symbol in symbols)


def names_in(value):
    """Find every card a scenario names, in its set-up and its steps."""
    found = set()
    if isinstance(value, dict):
        for key, inner in value.items():
            if key in NAMED and isinstance(inner, str):
                found.add(inner.split(" (player ")[0])
            found |= names_in(inner)
    elif isinstance(value, list):
        for inner in value:
            found |= names_in(inner)
    elif isinstance(value, str):
        found.add(value.split(" (player ")[0])
    return found


def write_game(
    game, cards, scenarios, item, fields, named, qualifier=lambda card: None
):
    """Write one game's catalog fixture, behaviours, manifest, and scenarios.

    `item` makes a card's item id, `fields` its row of the catalog fixture, `named` what
    a scenario calls it, and `qualifier` the word a list tells it from other cards of
    its name by, if any.
    """
    behaviours = ROOT / f"engine/behaviours/{game}"
    fixture = ROOT / f"engine/contracts/fixtures/{game}.json"
    for kind, listed in [
        ("card", [item(card) for card in cards]),
        ("scenario", [one["name"] for one in scenarios]),
    ]:
        twice = sorted({name for name in listed if listed.count(name) > 1})
        if twice:
            raise SystemExit(f"more than one {kind} is named {twice}")
    uses = {
        one["name"]: names_in(one["setup"]) | names_in(one["steps"])
        for one in scenarios
    }

    rows = [{"id": item(card), "fields": fields(card)} for card in cards]
    names = [{"item_id": item(card), "name": card["name"]} for card in cards]
    for row, card in zip(names, cards, strict=True):
        if qualifier(card):
            row["qualifier"] = qualifier(card)
    dump(fixture, {"names": names, "products": [], "rows": rows})
    catalog_sha = hashlib.sha256(fixture.read_bytes()).hexdigest()

    for old in list(behaviours.glob("*.json")) + list(
        (behaviours / "scenarios").glob("*.json")
    ):
        old.unlink()
    items = {}
    for card in cards:
        tests = sorted(name for name, used in uses.items() if named(card) in used)
        document = {
            "language_version": LANGUAGE,
            "item_id": item(card),
            "source": "hand-written",
            "status": "tested" if tests else "executes",
            "tests": tests,
            "behaviour": {key: card[key] for key in VALUES if key in card},
        }
        dump(behaviours / f"{document['item_id']}.json", document)
        items[document["item_id"]] = document["status"]
    manifest = {
        "dataset": "behaviours",
        "game": game,
        "language_version": LANGUAGE,
        "built_from": {**CATALOG, "manifest_sha256": catalog_sha},
        "items": dict(sorted(items.items())),
    }
    dump(behaviours / "manifest.json", manifest)
    for one in scenarios:
        dump(behaviours / "scenarios" / f"{one['name']}.json", one)
    print(
        game,
        len(cards),
        "behaviours,",
        len(scenarios),
        "scenarios, catalog",
        catalog_sha,
    )


def magic_fields(card):
    """Make a Magic card's row of the catalog fixture."""
    cost = card.get("cost")
    colours = [colour for colour in COLOURS if colour in (cost or "")]
    return {
        "name": card["name"],
        "type": card["type"],
        "mana_value": mana_value(cost),
        "colors": colours,
        "color_identity": colours,
        "component": "card",
        "lang": "en",
    }


def fab_fields(card):
    """Make a Flesh and Blood card's row of the catalog fixture."""
    found = {
        "name": card["name"],
        "type": card["type"],
        "component": "card",
        "lang": "en",
    }
    if "pitch" in card:
        found["pitch"] = card["pitch"]
    return found


def splice(readme, marks, table):
    """Put a table between a pair of marks in the README."""
    before, rest = readme.split(marks[0])
    after = rest.split(marks[1])[1]
    return f"{before}{marks[0]}\n{table}\n{marks[1]}{after}"


def main():
    """Write every file."""
    cards = [card for table in TABLES for card in table.CARDS]
    scenarios = [scenario for table in TABLES for scenario in table.SCENARIOS]
    write_game(
        "mtg",
        cards,
        scenarios,
        lambda card: slug(card["name"]),
        magic_fields,
        lambda card: card["name"],
    )
    write_game(
        "fab", fab.CARDS, fab.SCENARIOS, fab.item, fab_fields, fab.item, fab.qualifier
    )
    readme = README.read_text()
    readme = splice(
        readme, MARKS, f"{coverage.table(scenarios)}\n\n{hardest.table(scenarios)}"
    )
    readme = splice(readme, FAB_MARKS, coverage.fab_table(fab.SCENARIOS))
    README.write_text(readme)


if __name__ == "__main__":
    main()
