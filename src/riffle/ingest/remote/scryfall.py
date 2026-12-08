"""Scryfall bulk data: each file kept by publish time, the set list, and daily prices.

Scryfall publishes its bulk files about twice a day (09:05 and 21:05 UTC on 2026-09-28):
default cards (each card in English, or in the one language it was printed in), all
cards (every language), oracle cards, unique artwork, rulings, and Tagger's oracle and
art tags. Each file is up until the next replaces it, so a publish not fetched in time
is gone. The watch (`riffle watch scryfall`) asks for each type when
riffle.watch.cadence says its next publish is due, learned from its own publish times;
the sync asks for every type (refresh). A run asks the bulk index once, one API request,
and downloads every file whose publish time it hasn't seen, from *.scryfall.io, which
has no rate limit. A link is followed only to a host Scryfall's definition names
(curation/sources/scryfall.toml), over https: a bulk index can't send a request anywhere
else. A download is read whole, then kept as served in

    <data_dir>/scryfall/bulk/<type>/<published>.jsonl.gz
        <published> its updated_at, in UTC
    <data_dir>/scryfall/bulk/checks.jsonl
        every publish seen, kept or not
    <data_dir>/scryfall/watch/<month>.jsonl
        every check of each type (riffle.watch.watching)

unless its contents, uncompressed, are byte for byte those of the newest file kept of
its type: then checks.jsonl records the publish, same_as that file, and nothing else is
written. A download that isn't whole gzip is set aside beside the kept files as
<published>-<fetched>.jsonl.gz.bad (riffle.watch.watching.claim), never deleted, and the
next refresh downloads the file again. Only the first broken copy of a publish is set
aside: a later one goes in checks.jsonl (its SHA-256, size and why, not_kept) and is
deleted, so a file served broken for days is kept once, not twice a day. Nothing kept is
ever removed.

The newest default-cards file is the bulk file: the card catalog in Postgres is loaded
from it by riffle.ingest.remote.scryfall_catalog. After each new one, one more API
request fetches the set list (parent sets and release dates, which card objects lack)
into <data_dir>/scryfall/sets.json, and into scryfall/sets/<fetched>.json whenever it
has changed; Scryfall gives it no publish time, so it's named by fetch time.
scryfall/sets/checks.jsonl records every fetch. Its pages are read up to the
definition's sets_pages_max, and a page that points back at one already read ends the
fetch with an error. Every file is written whole and synced, and every check line synced
as it's added (riffle.common.files). Headers and 429 handling: riffle.net.

Since 2026-07-20 bulk files are gzipped JSON Lines only, linked from
`jsonl_download_uri`. The old `download_uri` (one big JSON array) is gone;
it's still read if present so an older cached file keeps working.

Prices: snapshot_prices() keeps the bulk file's prices for its day in
<data_dir>/scryfall/daily/<day>.jsonl.gz, one line per printing, {"id": ..., "prices":
{...}} exactly as Scryfall gave them (strings, in USD, EUR, and MTGO tix), where <day>
is the date the bulk file was published. The day's first file gives them; the second
file's prices stay in its kept copy. A kept file found cut short or corrupt then is set
aside as <stem>-<UTC time>.<suffix>.bad, and the next online refresh downloads it again.

Before 0.4.0 Riffle kept only the latest default-cards file, as
<data_dir>/default-cards.jsonl.gz, with its publish time in bulk-meta.json, and deleted
the one before. The first refresh moves that file into scryfall/bulk/default_cards/. One
whose publish time bulk-meta.json doesn't give is left where it is: a file's own time
isn't taken for when Scryfall published it. The set list kept before 0.4.0 is copied
once to scryfall/sets/before-0.4.0.json, since nothing says when it was fetched.
"""

import functools
import gzip
import hashlib
import json
import shutil
import time
import zlib
from collections.abc import Callable, Iterator
from contextlib import suppress
from datetime import UTC, date, datetime
from pathlib import Path
from typing import Any
from urllib.parse import urlsplit

from riffle import curation, net, runs, times
from riffle.common import hashing
from riffle.common.files import append_line, atomic_write, replacing
from riffle.common.times import parse
from riffle.config import data_dir
from riffle.progress import SILENT, Step, Tracker, contained, failure
from riffle.sources import definition
from riffle.watch import watching

BULK_INDEX = "https://api.scryfall.com/bulk-data"
SETS = "https://api.scryfall.com/sets"
# Seconds between api.scryfall.com requests, as Scryfall asks: between set list pages.
API_PAUSE = 0.1
# The bulk file the catalog and prices are read from.
DEFAULT = "default_cards"
# The name of Scryfall's watch lock and log (riffle.watch.watching).
STORE = "scryfall"


# A file set aside as unreadable; kept, never read.
BAD = ".bad"
STAMP = "%Y-%m-%dT%H%M%SZ"
# How much of a kept file's name is its stamp.
STAMPED = len("2026-09-28T090539Z")
# The set list kept before 0.4.0, whose fetch time nothing says.
SETS_BEFORE = "before-0.4.0.json"


@functools.cache
def defined() -> definition.Definition:
    """Return Scryfall's definition: hosts that may be asked, and how many set pages."""
    return definition.read(curation.sources()[STORE])


def _named(url: str) -> str:
    """Return a link Scryfall answered, once it's https on a host its definition names.

    Raises:
        net.FetchError: It isn't, so nothing is asked of it.
    """
    parts = urlsplit(url)
    if parts.scheme != "https" or parts.hostname not in defined().hosts:
        raise net.FetchError(
            f"not asked: {url} is not an https host Scryfall's definition names"
        )
    return url


class CorruptBulk(ValueError):
    """The kept bulk file is cut short or corrupt."""


def meta_path() -> Path:
    """Return where Riffle kept the publish time of its one bulk file before 0.4.0."""
    return data_dir() / "bulk-meta.json"


def _kept_published() -> datetime | None:
    """Return when Scryfall published the bulk file kept before 0.4.0 (bulk-meta.json).

    Returns None when that's missing or can't be read.
    """
    try:
        meta = json.loads(meta_path().read_text())
    except (OSError, ValueError):
        return None
    return _published(meta.get("updated_at")) if isinstance(meta, dict) else None


def _stamp(t: datetime) -> str:
    return t.astimezone(UTC).strftime(STAMP)


def bulk_dir(kind: str = DEFAULT) -> Path:
    """Return the folder where the files of a bulk type are kept."""
    return data_dir() / "scryfall" / "bulk" / kind


def checks_path() -> Path:
    """Return the check log: every publish seen, kept or not."""
    return data_dir() / "scryfall" / "bulk" / "checks.jsonl"


def sets_path() -> Path:
    """Return where the set list fetched last is saved."""
    return data_dir() / "scryfall" / "sets.json"


def sets_dir() -> Path:
    """Return the folder of set lists, each named by fetch time, and their check log."""
    return data_dir() / "scryfall" / "sets"


def _append(log: Path, line: dict[str, Any]) -> None:
    append_line(log, json.dumps(line))


def _digest(path: Path, gzipped: bool | None = None) -> str:
    """Return the SHA-256 of a file's contents, uncompressed when it's gzip.

    Whether it's gzip comes from its name unless gzipped says. Reads it whole, so a file
    cut short or corrupt raises here.
    """
    h = hashlib.sha256()
    opener = (
        gzip.open
        if (path.name.endswith(".gz") if gzipped is None else gzipped)
        else open
    )
    with opener(path, "rb") as f:
        while chunk := f.read(1 << 20):
            h.update(chunk)
    return h.hexdigest()


def _set_aside(path: Path, now: datetime) -> Path:
    """Rename path to <stem>-<now>.<rest>.bad beside it; it is never deleted.

    See riffle.watch.watching.claim.
    """
    stem, _, rest = path.name.partition(".")
    dest = watching.claim(path.parent, stem, f".{rest}{BAD}", now)
    watching.put(path, dest)
    return dest


def fetch_sets() -> Path:
    """Fetch Scryfall's set list, every page of it, and save it as one list object.

    Each next page must be on a host the definition names, never one already read, and
    no more than its sets_pages_max.

    Raises:
        net.FetchError: A page is missing or isn't the set list, or the paging goes
            wrong.
    """
    most = int(defined().option("sets_pages_max"))
    found: list[dict[str, Any]] = []
    seen: set[str] = set()
    url: str | None = SETS
    while url:
        if url in seen:
            raise net.FetchError(
                f"Scryfall's set list points back at a page already read ({url})"
            )
        if len(seen) == most:
            raise net.FetchError(f"Scryfall's set list runs past {most} pages")
        seen.add(url)
        body = net.get(url, accept="application/json")
        if body is None:
            raise net.FetchError(f"Scryfall's set list is missing ({url})")
        page = json.loads(body)
        if not isinstance(page.get("data"), list):
            raise net.FetchError("Scryfall's set list isn't the expected JSON")
        found += page["data"]
        url = _named(str(page.get("next_page"))) if page.get("has_more") else None
        if url:
            time.sleep(API_PAUSE)
    atomic_write(
        sets_path(), json.dumps({"object": "list", "has_more": False, "data": found})
    )
    return sets_path()


def read_sets(path: Path | None = None) -> list[dict[str, Any]]:
    """Return the saved set list; empty if there's none yet."""
    path = path or sets_path()
    return json.loads(path.read_text(encoding="utf-8"))["data"] if path.exists() else []


def _kept_sets() -> list[Path]:
    """Return the set lists kept by fetch time, oldest first."""
    return sorted(sets_dir().glob("[0-9]*.json"))


def _adopt_sets() -> None:
    """Copy a set list kept before 0.4.0 to SETS_BEFORE in scryfall/sets/.

    This happens only while scryfall/sets/ holds no copy, so it comes first.

    Nothing says when it was fetched, so it isn't named by a time.
    """
    if sets_path().exists() and not any(sets_dir().glob("*.json")):
        sets_dir().mkdir(parents=True, exist_ok=True)
        shutil.copyfile(sets_path(), sets_dir() / SETS_BEFORE)


def keep_sets(fetched: datetime) -> str:
    """Keep a copy of the just-fetched sets.json in scryfall/sets/.

    Skip it when the newest copy there is the same.

    Either way the fetch goes in the check log. Returns what the step says.
    """
    log = sets_dir() / "checks.jsonl"
    sha = hashing.sha256(sets_path())
    kept = _kept_sets()
    newest = kept[-1] if kept else None
    line = {"fetched": _stamp(fetched), "sha256": sha}
    if newest is not None and hashing.sha256(newest) == sha:
        _append(log, line | {"same_as": newest.name})
        return f"unchanged since {times.shown(_from_stamp(newest.name))}"
    dest = sets_dir() / f"{_stamp(fetched)}.json"
    atomic_write(dest, sets_path().read_bytes())
    _append(log, line | {"kept": dest.name})
    return "changed, kept" if newest is not None else "kept"


def _published(stamp: object) -> datetime | None:
    """Return a bulk file's updated_at as a time; None unless it's a zoned time."""
    try:
        return parse(stamp) if isinstance(stamp, str) else None
    except ValueError:
        return None


def _from_stamp(name: str) -> datetime:
    """Return the time a kept file's name starts with (2026-09-28T090539Z...)."""
    return datetime.strptime(name[:STAMPED], STAMP).replace(tzinfo=UTC)


def bulk_index() -> list[dict[str, Any]]:
    """Return every bulk file Scryfall lists, as the bulk index gives them.

    Raises:
        net.FetchError: The index can't be had or read; the error names it (net.NoAnswer
            when Scryfall gave no answer).
    """
    try:
        body = net.get(BULK_INDEX, accept="application/json")
    except net.FetchError as e:
        raise type(e)(f"Scryfall's bulk index: {e}") from e
    if body is None:
        raise net.FetchError(f"Scryfall's bulk index is missing ({BULK_INDEX})")
    try:
        entries = json.loads(body).get("data")
    except (ValueError, AttributeError):
        entries = None
    if not isinstance(entries, list) or not all(
        isinstance(e, dict) and e.get("type") for e in entries
    ):
        raise net.FetchError("Scryfall's bulk index isn't the expected JSON")
    return entries


def kept_files(kind: str = DEFAULT) -> list[Path]:
    """Return the files kept of a type, oldest first by publish time.

    A second copy of one publish, named <published>-<fetched>, comes after the first.
    """
    files = [
        p
        for p in bulk_dir(kind).glob("*.json*")
        if not p.name.endswith((".part", ".new", BAD))
    ]
    return sorted(files, key=lambda p: p.name.split(".")[0])


def _seen(kind: str, published: datetime) -> bool:
    """Say whether this publish is kept, or checked and found the same as a kept file.

    A kept file set aside as unreadable doesn't count, so the next refresh fetches it
    again.
    """
    stamp = _stamp(published)
    kept = kept_files(kind)
    if any(p.name.startswith(stamp) for p in kept):
        return True
    names = {p.name for p in kept}
    return any(
        line.get("type") == kind
        and line.get("stamp") == stamp
        and line.get("same_as") in names
        for line in watching.lines(checks_path())
    )


def download_url(info: dict[str, Any]) -> tuple[str, str]:
    """Return (url, the kept file's suffix): JSONL.gz now, else the old JSON array.

    Raises:
        net.FetchError: The entry has no link, or one to a host Scryfall's definition
            doesn't name.
    """
    if info.get("jsonl_download_uri"):
        return _named(str(info["jsonl_download_uri"])), ".jsonl.gz"
    if info.get("download_uri"):
        return _named(str(info["download_uri"])), ".json"
    raise net.FetchError(f"Scryfall bulk entry has no download link: {sorted(info)}")


def _kept_digest(kind: str, path: Path) -> str:
    """Return a kept file's digest, from the check log, else read from the file."""
    for line in reversed(watching.lines(checks_path())):
        if (
            line.get("type") == kind
            and line.get("kept") == path.name
            and line.get("sha256")
        ):
            return str(line["sha256"])
    return _digest(path)


def download(
    info: dict[str, Any], fetched: datetime, progress: net.Progress | None = None
) -> tuple[Path, bool]:
    """Download the bulk file info names (a bulk index entry) at fetched, and keep it.

    It's kept unless its contents are the newest kept file's of its type. Returns (the
    file kept, or that newest one; whether it was kept now). A download that isn't whole
    gzip is set aside and raises.
    """
    kind = str(info.get("type") or DEFAULT)
    published = _published(info.get("updated_at"))
    if published is None:
        raise net.FetchError(f"Scryfall's {kind} entry has no publish time")
    url, suffix = download_url(info)
    name = f"{_stamp(published)}{suffix}"
    fresh = bulk_dir(kind) / f"{name}.new"
    if net.download(url, fresh, progress=progress) is None:
        raise net.FetchError(f"Scryfall's {kind} file is missing ({url})")
    with fresh.open("rb") as f:
        gz = f.read(2) == b"\x1f\x8b"
    try:
        if suffix.endswith(".gz") and not gz:
            raise gzip.BadGzipFile(
                "isn't gzip — Scryfall's format may have changed again"
            )
        sha = _digest(fresh, gzipped=suffix.endswith(".gz"))
    except (OSError, EOFError, zlib.error) as e:
        why = f"is cut short or corrupt ({e or type(e).__name__})"
        if suffix.endswith(".gz") and not gz:
            why = str(e)
        earlier = sorted(bulk_dir(kind).glob(f"{_stamp(published)}*{BAD}"))
        # A file served broken for days is kept once, not at every refresh.
        if earlier:
            line: dict[str, Any] = {
                "type": kind,
                "stamp": _stamp(published),
                "fetched": _stamp(fetched),
            }
            line |= {
                "size": fresh.stat().st_size,
                "served_sha256": hashing.sha256(fresh),
                "bad": why,
            }
            fresh.unlink()
            _append(checks_path(), line | {"not_kept": True, "aside": earlier[0].name})
            said = f"a copy of this publish is set aside already as {earlier[0].name}"
            raise net.FetchError(
                f"the {kind} file {why}; {said}, asked again next run"
            ) from e
        aside = watching.claim(
            bulk_dir(kind), _stamp(published), f"{suffix}{BAD}", fetched
        )
        watching.put(fresh, aside)
        raise net.FetchError(
            f"the {kind} file {why}; set aside as {aside.name}, asked again next run"
        ) from e
    line = {
        "type": kind,
        "published": info.get("updated_at"),
        "stamp": _stamp(published),
        "fetched": _stamp(fetched),
        "size": fresh.stat().st_size,
        "sha256": sha,
    }
    kept = kept_files(kind)
    if kept and _kept_digest(kind, kept[-1]) == sha:
        # The same contents as a file kept: the check log records this publish.
        fresh.unlink()
        _append(checks_path(), line | {"same_as": kept[-1].name})
        return kept[-1], False
    dest = bulk_dir(kind) / name
    # This publish is kept already and came again different: keep both.
    if dest.exists():
        dest = watching.claim(bulk_dir(kind), _stamp(published), suffix, fetched)
    watching.put(fresh, dest)
    _append(checks_path(), line | {"kept": dest.name})
    return dest, True


def _adopt() -> None:
    """Move the bulk file kept before 0.4.0 into scryfall/bulk/default_cards/.

    That file is <data_dir>/default-cards.*.

    It's named by its publish time from bulk-meta.json. One whose publish time can't be
    read, one set aside as unreadable, or one whose name is taken already is left where
    it is: a file's own time isn't taken for when Scryfall published it.
    """
    when = _kept_published()
    for old in sorted(data_dir().glob("default-cards.*")):
        if when is not None and not old.name.endswith((".part", ".new", BAD)):
            suffix = ".jsonl.gz" if ".jsonl.gz" in old.name else ".json"
            dest = bulk_dir() / f"{_stamp(when)}{suffix}"
            if not dest.exists():
                dest.parent.mkdir(parents=True, exist_ok=True)
                old.replace(dest)


def _when(path: Path) -> str:
    return f"the {times.shown(_from_stamp(path.name))} file"


def label(kind: str) -> str:
    """Return the name a bulk type's step shows, such as "Scryfall default cards"."""
    return f"Scryfall {kind.replace('_', ' ')}"


def kinds() -> list[str]:
    """Return the bulk types watched, as the store has them.

    Default cards come first, then every other type kept or checked so far. A type the
    bulk index lists beyond these is kept the run it's first seen (watch).
    """
    root = data_dir() / "scryfall" / "bulk"
    found = (
        {path.name for path in root.iterdir() if path.is_dir()}
        if root.is_dir()
        else set()
    )
    found |= {
        line["type"]
        for line in watching.lines(checks_path())
        if isinstance(line.get("type"), str)
    }
    return [DEFAULT, *sorted(found - {DEFAULT})]


def publishes(kind: str) -> list[datetime]:
    """Return when each publish of a type was made, oldest first.

    That's every file kept, and every publish the check log has kept or found the same
    as one kept. One publish counts once, however many copies of it are kept: these
    times give the gaps its watch learns from (riffle.watch.cadence).
    """
    found = {
        made
        for path in kept_files(kind)
        if (made := runs.parse(path.name[:STAMPED])) is not None
    }
    for line in watching.lines(checks_path()):
        if line.get("type") == kind and (line.get("kept") or line.get("same_as")):
            made = runs.parse(str(line.get("stamp", "")))
            if made is not None:
                found.add(made)
    return sorted(found)


class _Index:
    """The bulk index, asked once a run, by the first type due.

    Each type after reads that answer.

    One that failed isn't asked again that run: each type after it fails saying so.
    """

    def __init__(self) -> None:
        # By type, in the index's order.
        self.entries: dict[str, dict[str, Any]] | None = None
        self.failed = False

    def __call__(self) -> dict[str, dict[str, Any]]:
        if self.failed:
            raise net.FetchError("not asked: Scryfall's bulk index failed")
        if self.entries is None:
            try:
                _adopt()
                self.entries = {str(entry["type"]): entry for entry in bulk_index()}
            except Exception:
                self.failed = True
                raise
        return self.entries


def _ask(
    kind: str, index: _Index, force: bool, step: Step, now: datetime
) -> dict[str, Any]:
    """Ask for one bulk type from the run's index; return the check's log entry.

    See riffle.watch.watching.

    A publish not seen is downloaded and kept (download), one seen is left alone, and
    step is ended saying which; force downloads it anyway. Default cards missing from
    the index fails; another type warns, since there's nothing to fetch.
    """
    info = index().get(kind)
    if info is None:
        if kind == DEFAULT:
            raise net.FetchError(f"no bulk file of type {DEFAULT}")
        step.warn("not in Scryfall's bulk index any more")
        return {"result": "missing"}
    published = _published(info.get("updated_at"))
    if published is None:
        raise net.FetchError(f"Scryfall's {kind} entry has no publish time")
    made = _stamp(published)
    if not force and _seen(kind, published):
        step.ok(f"current, the {times.shown(published)} file")
        return {"result": "known", "made": made}
    path, kept = download(info, now, progress=step.update)
    if not kept:
        step.ok(f"the same as {_when(path)}; not kept twice")
        return {"result": "new", "made": made, "same_as": path.name}
    size = path.stat().st_size
    step.ok(f"kept {_when(path)}, {size / 1e6:,.1f} MB")
    return {
        "result": "kept",
        "made": made,
        "file": path.relative_to(data_dir()).as_posix(),
        "size": size,
    }


def watch(
    tracker: Tracker = SILENT,
    clock: Callable[[], datetime] = times.now,
    always: bool = False,
    force: bool = False,
) -> watching.Watch:
    """Ask for each bulk type when riffle.watch.cadence says it is due, or always.

    Always is for the sync. Each publish not seen is kept (riffle.watch.watching.many),
    with the bulk index asked once a run. Then, from the same index, a type no list
    knows yet is kept, and after a new default-cards file (or with no set list yet) the
    set list is fetched. force downloads default cards again.
    """
    index = _Index()
    # Each type asked without failing: its result.
    answered: dict[str, str] = {}

    def listed(kind: str) -> watching.Listed:
        def ask(tags: dict[str, str], now: datetime, step: Step) -> dict[str, Any]:
            entry = _ask(kind, index, force and kind == DEFAULT, step, now)
            answered[kind] = entry["result"]
            return entry

        return watching.Listed(
            kind,
            label(kind),
            bulk_dir(kind),
            ask,
            noun="file",
            history=lambda: publishes(kind),
        )

    known = kinds()

    def then(run: watching.Pass) -> None:
        for kind in index.entries or {}:
            if kind not in known:
                run.ask(listed(kind))
        default = answered.get(DEFAULT)
        if default in watching.FOUND or (
            default is not None and not sets_path().exists()
        ):
            refresh_sets(run.tracker, run.clock())

    return watching.many(
        STORE,
        "Scryfall",
        [listed(kind) for kind in known],
        tracker,
        clock,
        always,
        then,
    )


def refresh(force: bool = False, tracker: Tracker = SILENT) -> None:
    """Run the sync's Scryfall step: every bulk type asked (watch, always).

    It runs under the store's watch lock, so a sync that finds the watch asking leaves
    it to the watch and carries on with the files kept. force downloads default cards
    again. A failure is reported on its own step, never raised.
    """
    with contained(tracker, label(DEFAULT), failure) as scope:
        # times.now is looked up at the call, not when watch was defined, so one clock
        # serves the run.
        watch(tracker=scope, clock=times.now, always=True, force=force)


def refresh_sets(tracker: Tracker, fetched: datetime) -> None:
    """Fetch the set list at fetched, and keep a copy when it's changed.

    The catalog builds any set the list lacks from what cards say, so a failure is
    reported, never raised: it can't stop a sync.
    """
    step = tracker.step("Scryfall set list")
    try:
        _adopt_sets()
        sets = read_sets(fetch_sets())
        note = keep_sets(fetched)
    # Whatever goes wrong is this step's failure: the sync goes on with the set list it
    # has.
    except Exception as e:  # noqa: BLE001
        step.fail(str(e))
        return
    step.ok(f"{len(sets):,} sets, {note}")


def prices_dir() -> Path:
    """Return the folder of the price days kept (snapshot_prices)."""
    return data_dir() / "scryfall" / "daily"


class Unreadable(ValueError):
    """A kept price day that can't be read: cut short, corrupt, or not JSON."""


def price_days() -> list[tuple[date, Path]]:
    """Return every price day kept (snapshot_prices), oldest first."""
    days = []
    for path in prices_dir().glob("????-??-??.jsonl.gz"):
        # A name that isn't a day's is no day's file.
        with suppress(ValueError):
            days.append((date.fromisoformat(path.name[:10]), path))
    return sorted(days)


# Where snapshot_prices puts a printing's ID on its line.
ID_FROM = len('{"id":"')


def day_prices(path: Path, scryfall_ids: set[str]) -> dict[str, dict[str, Any]]:
    """Return the prices a kept day gives these printings, by Scryfall ID.

    Only their lines are parsed: a day holds every printing, about 118,000.
    """
    found: dict[str, dict[str, Any]] = {}
    try:
        with gzip.open(path, "rt", encoding="utf-8") as f:
            for line in f:
                if line[ID_FROM : line.find('"', ID_FROM)] in scryfall_ids:
                    card = json.loads(line)
                    found[card["id"]] = card.get("prices") or {}
    except (OSError, EOFError, zlib.error, ValueError, KeyError) as e:
        raise Unreadable(f"{path.name} can't be read ({e or type(e).__name__})") from e
    return found


def bulk_file() -> Path | None:
    """Return the newest default-cards file kept, or the one kept before 0.4.0.

    The one kept before 0.4.0 is returned until the first refresh moves it.
    """
    kept = kept_files(DEFAULT)
    if kept:
        return kept[-1]
    old = [
        p
        for p in data_dir().glob("default-cards.*")
        if not p.name.endswith((".part", ".new", BAD))
    ]
    return max(old, key=lambda p: p.stat().st_mtime) if old else None


def cards(bulk: Path) -> Iterator[dict[str, Any]]:
    """Yield every card object in a bulk file.

    The file is JSON Lines, gzipped or not, or the old JSON array.
    """
    if ".jsonl" in bulk.name:
        opener = gzip.open if bulk.name.endswith(".gz") else open
        with opener(bulk, "rt", encoding="utf-8") as f:
            for line in f:
                if line.strip():
                    yield json.loads(line)
    else:
        with bulk.open(encoding="utf-8") as f:
            yield from json.load(f)


def bulk_updated_at(bulk: Path) -> datetime:
    """Return when Scryfall published the bulk file.

    That's the time its name starts with, or for the file kept before 0.4.0
    bulk-meta.json's updated_at.

    Raises:
        ValueError: The file kept before 0.4.0 has no publish time to read: its own time
            isn't taken for one.
    """
    if bulk.parent == bulk_dir():
        return _from_stamp(bulk.name)
    published = _kept_published()
    if published is None:
        raise ValueError(
            f"{bulk.name} has no publish time: bulk-meta.json can't be read; run "
            "riffle ingest scryfall"
        )
    return published


def bulk_day(bulk: Path) -> date:
    """Return the day the bulk file's prices are for."""
    return bulk_updated_at(bulk).date()


def snapshot_prices(now: datetime | None = None) -> tuple[Path, bool]:
    """Keep the bulk file's prices for its day, written whole and synced.

    Returns (file, whether it was written now). A bulk file cut short or corrupt is set
    aside, named by now (the clock's time when not given), so the next online refresh
    downloads it again, and CorruptBulk says so.
    """
    bulk = bulk_file()
    if bulk is None:
        raise FileNotFoundError("no Scryfall bulk file yet")
    dest = prices_dir() / f"{bulk_day(bulk).isoformat()}.jsonl.gz"
    if dest.exists():
        return dest, False
    try:
        with replacing(dest) as part, gzip.open(part, "wt", encoding="utf-8") as out:
            for card in cards(bulk):
                line = json.dumps(
                    {"id": card["id"], "prices": card.get("prices")},
                    separators=(",", ":"),
                )
                out.write(line + "\n")
    except (EOFError, zlib.error, gzip.BadGzipFile) as e:
        aside = _set_aside(bulk, now or times.now())
        raise CorruptBulk(
            f"{bulk.name} is cut short or corrupt ({e or type(e).__name__}); set aside "
            f"as {aside.name}, and downloaded again by the next online sync"
        ) from e
    return dest, True
