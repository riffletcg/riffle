"""Write a behaviours release for one catalog release, ready for the platform's release step.

The behaviours in `engine/behaviours/<game>` are the source: each is keyed by a name of its own
and names the stand-in catalog the tests read. A release is made for one real catalog release.
Each behaviour is keyed by the item of that release with the same name and, in a game whose cards
have one, the same pitch, as the three cards of a Flesh and Blood pitch triplet share a name. The
manifest names the catalog release, the build, when it ran, and where, as the release step
requires.

Run it in the published image, from a checkout at a tag, once for each game:

    uv run python engine/scripts/release.py <catalog release folder> <out folder> [--game fab]

and publish the folder it writes with `riffle.releases.publish_external`.
"""

import argparse
import hashlib
import json
import os
import tomllib
from datetime import UTC, datetime
from pathlib import Path

import pyarrow.parquet as pq

from riffle.build import manifests
from riffle.releases import staging

ROOT = Path(__file__).resolve().parents[2]
ENGINE = ROOT / "engine/crates/engine/Cargo.toml"


def environment() -> dict:
    """Return where this build runs, in the release's shape; refused outside an image or a tag."""
    built = {
        "build_id": "engine",
        "environment": manifests.environment(os.environ.get(manifests.IMAGE)),
        "code": manifests.code(ROOT),
        "engine": {"riffle-engine": tomllib.loads(ENGINE.read_text())["package"]["version"]},
        "parquet": {},
        "curation": {"commit": None},
    }
    held = staging.environment(built)
    held.pop("parquet")
    return held


def release(catalog: Path, out: Path, *, game: str = "mtg", ran: dict, created: datetime) -> Path:
    """Write the behaviours of a game for a catalog release into an empty folder.

    Args:
        catalog: The catalog release's folder, with its manifest and its items table.
        out: The folder to write, which must not exist.
        game: The game whose behaviours are written.
        ran: Where the build ran, as `environment` returns it.
        created: When the build ran.

    Returns:
        The folder written.
    """
    held = json.loads((catalog / "manifest.json").read_text())
    if held["dataset"] != "catalog":
        raise SystemExit(f"{catalog} is a release of {held['dataset']}, not of the catalog")
    items = pq.read_table(catalog / "items.parquet", columns=["item_id", "game_id", "name"]).to_pylist()
    pitches = pitched(catalog)
    named = {}
    for item in items:
        if item["game_id"] == game:
            named.setdefault((item["name"], pitches.get(item["item_id"])), []).append(item["item_id"])
    out.mkdir(parents=True)
    statuses = {}
    for path in sorted((ROOT / "engine/behaviours" / game).glob("*.json")):
        document = json.loads(path.read_text())
        if path.name != "manifest.json":
            behaviour = document["behaviour"]
            for item_id in named.get((behaviour["name"], behaviour.get("pitch")), []):
                keyed = {**document, "item_id": item_id}
                (out / f"{item_id}.json").write_text(json.dumps(keyed, indent=2, ensure_ascii=False) + "\n")
                statuses[item_id] = document["status"]
    source = json.loads((ROOT / "engine/behaviours" / game / "manifest.json").read_text())
    stamp = created.astimezone(UTC)
    manifest = {
        "dataset": "behaviours",
        "game": game,
        "language_version": source["language_version"],
        "built_from": {
            "dataset": "catalog",
            "version": held["version"],
            "manifest_sha256": hashlib.sha256((catalog / "manifest.json").read_bytes()).hexdigest(),
        },
        "build_id": f"{stamp:%Y%m%dT%H%M%SZ}-{ran['code']['commit'][:7]}",
        "created": stamp.strftime("%Y-%m-%dT%H:%M:%SZ"),
        "environment": ran,
        "items": dict(sorted(statuses.items())),
    }
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    return out


def pitched(catalog: Path) -> dict[str, int]:
    """Return each item's pitch from the catalog release's faces, for the items that have one."""
    faces = pq.read_table(catalog / "faces.parquet", columns=["item_id", "face", "extra"]).to_pylist()
    found = {}
    for face in faces:
        pitch = json.loads(face["extra"] or "{}").get("pitch") if face["face"] == 0 else None
        if pitch is not None:
            found[face["item_id"]] = pitch
    return found


def main() -> None:
    """Write the release the command line names."""
    parser = argparse.ArgumentParser(description="Write a behaviours release for a catalog release.")
    parser.add_argument("catalog", type=Path, help="the catalog release's folder")
    parser.add_argument("out", type=Path, help="the folder to write, which must not exist")
    parser.add_argument("--game", default="mtg", help="the game whose behaviours are written")
    given = parser.parse_args()
    written = release(given.catalog, given.out, game=given.game, ran=environment(), created=datetime.now(UTC))
    print(f"{len(list(written.glob('*.json'))) - 1} behaviours written to {written}")


if __name__ == "__main__":
    main()
