"""Read and retain MTGO events and raw payloads."""

import gzip
import json
from collections import Counter
from collections.abc import Iterable, Iterator
from dataclasses import asdict
from datetime import date, datetime
from pathlib import Path
from typing import Any

from riffle import files, trickle
from riffle.common import files as common_files
from riffle.config import data_dir
from riffle.ingest.mtgo import pages as pages_mod
from riffle.models.metagame import Event


def store_dir() -> Path:
    """Return the folder MTGO events are kept in."""
    return data_dir() / "mtgo"


def event_path(slug: str) -> Path:
    """Return where an event is kept: under its year and month.

    So a command that reads recent events lists only their months' folders.
    """
    parsed = pages_mod.parse_slug(slug)
    if parsed is None:
        return store_dir() / f"{slug}.json"
    return store_dir() / parsed[1][:4] / parsed[1][5:7] / f"{slug}.json"


def stored_path(slug: str) -> Path:
    """Return the event's file: under its month, or in the store's top folder.

    Earlier builds kept every event in the top folder until the next trickle run moved
    it.
    """
    path, top = event_path(slug), store_dir() / f"{slug}.json"
    return top if not path.exists() and top.exists() else path


def save(event: Event) -> Path:
    """Save an event whole or not at all: a run cut off mid-write leaves no event file.

    Returns:
        Where the event is kept.
    """
    path = event_path(event.slug)
    with files.replacing(path) as part:
        part.write_text(json.dumps(asdict(event), indent=1), encoding="utf-8")
    return path


def _event_files(folder: Path, since: date | None) -> Iterator[Path]:
    """Yield every event file in the store, skipping the months before since.

    The top folder's come first, kept there by earlier builds, then each month's. A
    top-folder copy of an event its month holds too is passed over, so no event is read
    twice; _file_events sets it aside.
    """
    if not folder.exists():
        return
    for path in folder.glob("*.json"):
        parsed = pages_mod.parse_slug(path.stem)
        if (
            parsed is None
            or not (folder / parsed[1][:4] / parsed[1][5:7] / path.name).exists()
        ):
            yield path
    first = since.isoformat()[:7] if since else ""
    for month in sorted(folder.glob("[0-9][0-9][0-9][0-9]/[0-9][0-9]")):
        if f"{month.parent.name}-{month.name}" >= first:
            yield from month.glob("*.json")


def kept_days(since: date | None = None) -> Counter[str]:
    """Count events stored with their decks by the dates in their names (riffle status).

    One dated before since is counted by its name, unread: a strip shows the days from
    since, and needs the earlier ones only to know where its first day is.
    """
    found: Counter[str] = Counter()
    first = since.isoformat() if since else ""
    for path in _event_files(store_dir(), None):
        parsed = pages_mod.parse_slug(path.stem)
        if parsed is not None and (parsed[1] < first or _has_decks(path)):
            found[parsed[1]] += 1
    return found


def _file_events() -> int:
    """Move the events earlier builds kept in the store's top folder under their months.

    It is a rename: nothing is rewritten, and a file whose name isn't an event's stays.
    One whose month holds it already is set aside beside it as <slug>.json.dup, both
    copies kept.

    Returns:
        How many events were moved.
    """
    moved = 0
    top = sorted(store_dir().glob("*.json")) if store_dir().exists() else []
    for path in [p for p in top if pages_mod.parse_slug(p.stem) is not None]:
        dest, dup = event_path(path.stem), path.with_name(f"{path.name}.dup")
        if not dest.exists():
            dest.parent.mkdir(parents=True, exist_ok=True)
            path.replace(dest)
            moved += 1
        elif not dup.exists():
            path.replace(dup)
    return moved


def load(
    fmt: str | Iterable[str] | None = None,
    since: date | None = None,
    kinds: Iterable[str] | None = None,
    folder: Path | None = None,
) -> list[Event]:
    """Return the stored events with decks, newest first.

    Only those of the formats, kinds, and dates asked come back.
    """
    folder = folder or store_dir()
    kinds = set(kinds or pages_mod.KINDS)
    fmts = {fmt} if isinstance(fmt, str) else set(fmt or ())
    first = since.isoformat() if since else ""
    events = []
    for p in _event_files(folder, since):
        e = Event.from_dict(json.loads(p.read_text(encoding="utf-8")))
        if (
            e.decks
            and (not fmts or e.format in fmts)
            and e.date >= first
            and e.kind in kinds
        ):
            events.append(e)
    return sorted(events, key=lambda e: (e.date, e.event_id), reverse=True)


def raw_path(slug: str) -> Path:
    """Return where the page's whole data object is kept.

    It is kept apart from the parsed events: load() reads every .json under the months'
    folders.
    """
    return store_dir() / "raw" / f"{slug}.json.gz"


def page_path(slug: str) -> Path:
    """Return where the event's page is kept as mtgo.com served it, gzipped."""
    return store_dir() / "raw" / f"{slug}.html.gz"


def save_raw(
    slug: str, data: dict[str, Any], url: str, fetched: datetime, page: bytes
) -> Path:
    """Keep an event's page as served, and its data object as mtgo.com gave it.

    The data object holds the standings, records, player IDs and per-printing rows. The
    page is written first, whole and synced, so a data object is never kept without its
    page.

    Returns:
        Where the data object is kept.
    """
    common_files.atomic_write(page_path(slug), gzip.compress(page, mtime=0))
    path = raw_path(slug)
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(path.name + ".part")
    payload = {
        "url": url,
        "fetched": trickle.stamp(fetched),
        "bytes": len(page),
        "data": data,
    }
    with gzip.open(tmp, "wt", encoding="utf-8") as f:
        json.dump(payload, f)
    tmp.replace(path)
    return path


def is_stored(slug: str) -> bool:
    """Say whether an event is stored with its decks.

    An empty event was saved before its lists were published, by older versions; it
    counts as not stored.
    """
    path = stored_path(slug)
    return path.exists() and _has_decks(path)


def _has_decks(path: Path) -> bool:
    """Say whether an event file holds decks; False when it can't be read."""
    try:
        return bool(json.loads(path.read_text(encoding="utf-8")).get("decks"))
    except (OSError, ValueError):
        return False
