r"""Write a catalog release's behaviours release, ready for the platform's release step.

For each catalog release, the checkout's parser reads every item of a game whose
behaviours are parsed, and the hand-written behaviours in `engine/behaviours/<game>` are
laid over what it read: a hand-written behaviour wins. An item the parser cannot read
gets a `needs_engine_change` document. A hand-written behaviour is keyed by a name of
its own and names the stand-in catalog the tests read; it is released for each item of
the catalog release with the same name and, in a game whose cards have one, the same
pitch, as the three cards of a Flesh and Blood pitch triplet share a name.

Given the release before it, the build carries an item's last tested behaviour forward
when its text can no longer be read, marked `carried`, and refuses a release in which an
item that was `tested` is no longer, unless the engine's changelog names the item in
this release's section.

The manifest names the catalog release, the build, when it ran, and where, as the
release step requires; the items of each game; and, as `parsed`, for each item whose
document the parser wrote, the parser's version and the lines it could not read. Each
item's document stays as the engine's language reads it. Run it in the published image,
from a checkout at a tag:

    uv run python engine/scripts/release.py <catalog release folder> <out folder> \
        [--previous <folder>]

and publish the folder it writes with `riffle.releases.publish_external`.
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import tomllib
from collections.abc import Callable, Iterable
from datetime import UTC, datetime
from pathlib import Path

import pyarrow.parquet as pq

from riffle.build import manifests
from riffle.releases import staging

ROOT = Path(__file__).resolve().parents[2]
ENGINE = ROOT / "engine/crates/engine/Cargo.toml"
BEHAVIOURS = ROOT / "engine/behaviours"
CHANGELOG = ROOT / "engine/CHANGELOG.md"
GAMES = tuple(sorted(path.parent.name for path in BEHAVIOURS.glob("*/manifest.json")))
"""The games written into a release: all of them, so that one behaviours release pairs
with one catalog release whichever game is played. `--game` writes one game's release
instead."""
PARSED = frozenset({"mtg"})
"""Games whose behaviours the parser reads (ADR 0047); other games' are hand-written."""
PARSER = (
    "cargo",
    "run",
    "--quiet",
    "--locked",
    "-p",
    "riffle-engine-parser",
    "--bin",
    "riffle-parse",
    "--",
)
"""The checkout's parser, so a release built at a tag is read by that tag's parser."""
FACE = (
    "item_id",
    "face",
    "name",
    "type_line",
    "rules_text",
    "cost",
    "power",
    "toughness",
    "loyalty",
)
"""What the parser reads of a face of an item, one face to a line of JSON."""

type Parse = Callable[[list[dict]], list[dict]]
"""Reads faces into one `{parser_version, unread, document}` an item.

It reads them as `riffle-parse release` does."""


def environment() -> dict:
    """Return where this build runs, in the release's shape.

    Refuse outside an image or a tag.
    """
    built = {
        "build_id": "engine",
        "environment": manifests.environment(os.environ.get(manifests.IMAGE)),
        "code": manifests.code(ROOT),
        "engine": {"riffle-engine": engine_version()},
        "parquet": {},
        "curation": {"commit": None},
    }
    held = staging.environment(built)
    held.pop("parquet")
    return held


def engine_version() -> str:
    """Return the version of the engine in this checkout."""
    return tomllib.loads(ENGINE.read_text())["package"]["version"]


def parsed(faces: list[dict]) -> list[dict]:
    """Read items with the checkout's parser.

    Give each document, the parser's version, and the lines not read.
    """
    lines = "".join(
        json.dumps({key: face[key] for key in FACE}) + "\n" for face in faces
    )
    done = subprocess.run(
        [*PARSER, "release"],
        input=lines,
        stdout=subprocess.PIPE,
        text=True,
        cwd=ROOT,
        check=True,
    )
    return [json.loads(line) for line in done.stdout.splitlines()]


def release(
    catalog: Path,
    out: Path,
    *,
    games: Iterable[str] = GAMES,
    ran: dict,
    created: datetime,
    parse: Parse = parsed,
    previous: Path | None = None,
    changelog: Path = CHANGELOG,
) -> Path:
    """Write the games' behaviours for a catalog release into a folder not yet there.

    Args:
        catalog: The catalog release's folder, with its manifest, its items, and their
            faces.
        out: The folder to write, which must not exist.
        games: The games whose behaviours are written.
        ran: Where the build ran, as `environment` returns it.
        created: When the build ran.
        parse: Reads faces into documents, as the parser does.
        previous: The behaviours release before this one, as the release step published
            it.
        changelog: The engine's changelog, whose section for this release names every
            item that is no longer `tested`.

    Returns:
        The folder written.

    Raises:
        Refused: The folder named is not a catalog release, the games' languages differ,
            or an item that was `tested` drops and the changelog does not name it.
    """
    held = json.loads((catalog / "manifest.json").read_text())
    if held["dataset"] != "catalog":
        raise staging.Refused(
            f"{catalog} is a release of {held['dataset']}, not of the catalog"
        )
    games = tuple(games)
    sources = [
        json.loads((BEHAVIOURS / game / "manifest.json").read_text()) for game in games
    ]
    languages = {source["language_version"] for source in sources}
    if len(languages) > 1:
        raise staging.Refused(
            f"the games' behaviours are written in languages {sorted(languages)}"
        )
    read = faces(catalog)
    listed = items(catalog, read)
    per_game = {game: written(game, listed, read, parse) for game in games}
    documents = {
        key: {
            **document,
            "face": document.get("face", 0),
            "carried": document.get("carried", False),
        }
        for found, _v in per_game.values()
        for key, document in found.items()
    }
    readings = {
        key: reading
        for _v, found in per_game.values()
        for key, reading in found.items()
    }
    if previous:
        before = {
            path.stem: json.loads(path.read_text())
            for path in (previous / "behaviours").glob("*.json")
        }
        documents = carried(documents, before)
        if lost := dropped(before, documents, notes(changelog)):
            raise staging.Refused(
                f"no longer tested, and not named in {changelog.name}'s section for "
                "this release: " + ", ".join(lost)
            )
    out.mkdir(parents=True)
    for key, document in sorted(documents.items()):
        (out / f"{key}.json").write_text(
            json.dumps(document, indent=2, ensure_ascii=False) + "\n"
        )
    stamp = created.astimezone(UTC)
    manifest = {
        "dataset": "behaviours",
        "games": {game: sorted(found) for game, (found, _v) in per_game.items()},
        "language_version": languages.pop(),
        "built_from": {
            "dataset": "catalog",
            "version": held["version"],
            "manifest_sha256": hashlib.sha256(
                (catalog / "manifest.json").read_bytes()
            ).hexdigest(),
        },
        "build_id": f"{stamp:%Y%m%dT%H%M%SZ}-{ran['code']['commit'][:7]}",
        "created": stamp.strftime("%Y-%m-%dT%H:%M:%SZ"),
        "environment": ran,
        "items": {
            key: document["status"] for key, document in sorted(documents.items())
        },
        "parsed": dict(sorted(readings.items())),
    }
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    return out


def faces(catalog: Path) -> list[dict]:
    """Return each face of a catalog release's items with its `extra` column values."""
    columns = [
        "item_id",
        "face",
        "game_id",
        "name",
        "type_line",
        "rules_text",
        "cost",
        "extra",
    ]
    found = []
    for face in pq.read_table(catalog / "faces.parquet", columns=columns).to_pylist():
        extra = json.loads(face.pop("extra") or "{}")
        found.append(
            face
            | {
                key: extra.get(key)
                for key in ("power", "toughness", "loyalty", "pitch")
            }
        )
    return found


def items(catalog: Path, faces: list[dict]) -> list[dict]:
    """Return each catalog-release item with its game, name, and first face's pitch."""
    pitches = {face["item_id"]: face["pitch"] for face in faces if face["face"] == 0}
    held = pq.read_table(
        catalog / "items.parquet", columns=["item_id", "game_id", "name"]
    ).to_pylist()
    return [item | {"pitch": pitches.get(item["item_id"])} for item in held]


def written(
    game: str, items: list[dict], faces: list[dict], parse: Parse
) -> tuple[dict[str, dict], dict[str, dict]]:
    """Return a game's item documents, and the parser's reading of each it wrote.

    An item's document is its hand-written behaviour, released for each item with its
    name and, where the game has one, its pitch; or else the one the parser wrote.
    """
    read = [face for face in faces if face["game_id"] == game]
    found, readings = {}, {}
    if game in PARSED and read:
        for each in parse(read):
            key = each["document"]["item_id"]
            found[key] = each["document"]
            readings[key] = {
                "parser_version": each["parser_version"],
                "unread": each["unread"],
            }
    named = {}
    for item in items:
        if item["game_id"] == game:
            named.setdefault((item["name"], item["pitch"]), []).append(item["item_id"])
    for path in sorted((BEHAVIOURS / game).glob("*.json")):
        if path.name != "manifest.json":
            document = json.loads(path.read_text())
            behaviour = document["behaviour"]
            for item_id in named.get((behaviour["name"], behaviour.get("pitch")), []):
                found[item_id] = {**document, "item_id": item_id}
                readings.pop(item_id, None)
    return found, readings


def carried(documents: dict[str, dict], before: dict[str, dict]) -> dict[str, dict]:
    """Carry each item's last tested behaviour over a rewording (ADR 0047).

    The rewording is one the parser cannot yet read.
    """
    kept = {}
    for key, document in documents.items():
        last = before.get(key, {})
        if (
            document["source"] == "needs_engine_change"
            and last.get("status") == "tested"
        ):
            kept[key] = last | {"carried": True}
        else:
            kept[key] = document
    return kept


def dropped(
    before: dict[str, dict], documents: dict[str, dict], said: str
) -> list[str]:
    """Return the name of each item that was `tested` and is no longer.

    An item is left out when `said` names it or its id.
    """
    return sorted(
        document["behaviour"]["name"]
        for key, document in before.items()
        if document["status"] == "tested"
        and documents.get(key, {}).get("status") != "tested"
        and document["behaviour"]["name"] not in said
        and key not in said
    )


def notes(changelog: Path) -> str:
    """Return what the changelog says of this release.

    That is its Unreleased section and the engine version's section.
    """
    sections = re.split(r"^## ", changelog.read_text(), flags=re.MULTILINE)
    return "".join(
        section
        for section in sections
        if section.startswith(("[Unreleased]", f"[{engine_version()}]"))
    )


def main() -> None:
    """Write the release the command line names."""
    parser = argparse.ArgumentParser(
        description="Write a behaviours release for a catalog release."
    )
    parser.add_argument("catalog", type=Path, help="the catalog release's folder")
    parser.add_argument(
        "out", type=Path, help="the folder to write, which must not exist"
    )
    parser.add_argument(
        "--game", choices=GAMES, help="write this game alone, rather than every game"
    )
    parser.add_argument(
        "--previous",
        type=Path,
        help="the behaviours release before this one, as published",
    )
    given = parser.parse_args()
    try:
        made = release(
            given.catalog,
            given.out,
            games=(given.game,) if given.game else GAMES,
            ran=environment(),
            created=datetime.now(UTC),
            previous=given.previous,
        )
    except staging.Refused as refused:
        raise SystemExit(str(refused)) from None
    print(f"{len(list(made.glob('*.json'))) - 1} behaviours written to {made}")


if __name__ == "__main__":
    main()
