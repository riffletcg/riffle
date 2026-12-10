"""Keep MTGJSON's daily Magic prices, 90 days back to start from, and its card catalog.

The prices are Card Kingdom's, TCGplayer's, Mana Pool's, Cardmarket's, and
Cardhoarder's, in one file; every file of the card catalog is kept, each build.

MTGJSON builds its files once a day, about 06:12 UTC by their Last-Modified, and serves
them hours later: the syncs at 13:00 UTC on 2026-09-28 and 2026-09-29 still found the
day before's. Its watch learns when each file goes online from its own checks
(riffle.watch.cadence), and asks from then. It serves them without a key, most beside a
.sha256 of themselves:

    https://mtgjson.com/api/v5/Meta.json
        the latest build's date and version
    https://mtgjson.com/api/v5/AllPricesToday.json.xz
        every printing's prices that day
    https://mtgjson.com/api/v5/AllPrices.json.xz
        the same for each of the past 90 days
    https://mtgjson.com/api/v5/AllPrintings.json.xz
        every set and card, and the rest of FILES

Every build of each file in FILES is kept (watch: `riffle watch mtgjson`, each asked
when riffle.watch.cadence says its next is due, with the ETag of the last one kept):
checked against its .sha256, unpacked whole within its bound (bound), its meta read when
it has one, and kept by the run rule (riffle.runs) under its Last-Modified, each file a
list of its own. A file that isn't whole (not xz, not the .sha256's, not JSON) is set
aside once a build, and asked for again. Meta.json doesn't say when a build is new: it's
written seconds before the file (the .sha256 too), so a check in between would find a
new Meta.json beside the old file. A build is kept even for a day an AllPrices file
covers: the two disagree about the same day in some cards.

Each new build of BuildManifest.json, the build's list of its files, is sorted before
it's kept (_sort): each file is kept (FILES, and AllPrices), left out by rule (another
form of a kept file, or LEFT_OUT), or new. A new file is held, set aside as served once
a build, and the step warns until it's given a rule; it warns too for a kept file the
manifest no longer lists.

    <data_dir>/mtgjson/lists/<list>/<run>/
        each file's lists, by the run rule: prices-today, all-printings, and the rest
    <data_dir>/mtgjson/watch/<month>.jsonl
        every check; for a file kept, its day (its meta's date, or the day it was
        built), its version, and the served file's SHA-256, size and ETag
        (riffle.watch.watching)
    <data_dir>/mtgjson/aside/<name>-<UTC time>.<suffix>
        one with no Last-Modified, one that isn't whole, a copy of a build kept that
        isn't the one kept, or a new file held, named by its Last-Modified
    <data_dir>/mtgjson/daily/<day>.json.xz
        AllPricesToday as the sync kept it before
    <data_dir>/mtgjson/90-days/<day>.json.xz
        AllPrices: <day> and the 90 days before it

AllPrices is kept as returned, checked against its .sha256 and to decompress whole
within MAX_FILE, and named by the date inside, by the sync (snapshot), holding the
store's lock (riffle.watch.watching.held) as the watch does: on the first run, and again
when a day in its window has no prices kept (the machine was off that day), at most once
every REFILL days, so a missed day is still inside the next file's window with two
months to spare. A day MTGJSON never built can't come back that way; a kept AllPrices
counts as covering its whole window. Nothing here reads the files back: the price loader
does. Headers, retries, and 429 handling: riffle.net.
"""

import json
import lzma
import re
from collections.abc import Callable
from contextlib import suppress
from dataclasses import dataclass, field
from datetime import date, datetime, timedelta
from functools import partial
from pathlib import Path
from typing import Any
from urllib.parse import quote

from riffle import net, runs, times
from riffle.common import hashing, words
from riffle.config import data_dir
from riffle.progress import SILENT, Step, Tracker
from riffle.sources import bodies
from riffle.sources.mtgjson import published, unruled
from riffle.watch import watching

BASE = "https://mtgjson.com/api/v5"
TODAY = "AllPricesToday.json.xz"
HISTORY = "AllPrices.json.xz"
STORE = "mtgjson"
# AllPricesToday in the watch log.
LIST = "prices-today"
# Days an AllPrices file counts as covering: its date and the 89 before (it has one
# more).
WINDOW = 90
# Days at least between AllPrices downloads that fill a missing day.
REFILL = 30
# The most bytes a file may unpack to before any of it is kept: GROWTH times what its
# last list kept unpacked to (bound), so a file that unpacks without end is refused long
# before it fills memory, and MAX_FILE for a file none of whose lists is kept yet. The
# biggest, AllDeckFiles' tar, was about 0.87 GB on 2026-09-29, and none has grown by
# half from one build to the next.
GROWTH = 4
MAX_FILE = 4 << 30
# The file's first object.
META = re.compile(rb'\A\s*\{\s*"meta"\s*:\s*(\{[^{}]*\})')


@dataclass(frozen=True)
class File:
    """One file of MTGJSON's build, kept as a list of its own."""

    # Its name in the watch log, and its folder in lists/.
    list: str
    # Under BASE.
    path: str
    # Its step: MTGJSON <label>.
    label: str
    # It must start with its meta, as a price file does.
    meta: bool = False
    # MTGJSON serves a .sha256 beside it.
    sha256: bool = True
    # The build's list of its files, each new one sorted before it's kept (_sort).
    manifest: bool = False

    @property
    def served(self) -> str:
        """Return its name as served, for a copy set aside: AllPrintings.json.xz."""
        return self.path.rsplit("/", 1)[-1]


# Every file of the build that's kept, AllPricesToday first so the rest never hold it
# up. Checked 2026-09-29 against its BuildManifest.json, and since against each new
# build's (_sort).
FILES = (
    File(LIST, TODAY, "prices today", meta=True),
    File("all-printings", "AllPrintings.json.xz", "AllPrintings", meta=True),
    File("all-identifiers", "AllIdentifiers.json.xz", "AllIdentifiers", meta=True),
    File("tcgplayer-skus", "TcgplayerSkus.json.xz", "TcgplayerSkus", meta=True),
    File("atomic-cards", "AtomicCards.json.xz", "AtomicCards", meta=True),
    File("all-deck-files", "AllDeckFiles.tar.xz", "AllDeckFiles"),
    File("card-identifiers", "csv/cardIdentifiers.csv.xz", "cardIdentifiers"),
    File(
        "cardmarket-identifiers",
        "CardmarketIdentifiers.json.xz",
        "CardmarketIdentifiers",
        meta=True,
    ),
    File("set-list", "SetList.json.xz", "SetList", meta=True),
    File("deck-list", "DeckList.json.xz", "DeckList", meta=True),
    File("keywords", "Keywords.json.xz", "Keywords", meta=True),
    File("card-types", "CardTypes.json.xz", "CardTypes", meta=True),
    File("enum-values", "EnumValues.json.xz", "EnumValues", meta=True),
    File("compiled-list", "CompiledList.json.xz", "CompiledList", meta=True),
    File("meta", "Meta.json.xz", "Meta", meta=True),
    File(
        "build-manifest",
        "BuildManifest.json",
        "BuildManifest",
        meta=True,
        sha256=False,
        manifest=True,
    ),
)

# The rest of the build is left out on purpose: another form of a kept file (the same
# name up to its first dot, as AllPrintings.sqlite or Meta.json), and each file one of
# these covers.
LEFT_OUT = re.compile(
    "|".join(
        (
            # each deck's own file, which AllDeckFiles holds
            r"decks/.*",
            # the build as CSV (but cardIdentifiers, the uuid-to-IDs file, kept) or
            # Parquet
            r"(csv|parquet)/.*",
            r"AllPrintings(CSV|Parquet)Files\..*",
            # each set's file (10E.json, CON_.json), which AllPrintings holds: checked
            # 2026-09-30
            r"[A-Z0-9_]+\..*",
            r"AllSetFiles\..*",
            # each format's file, which AllPrintings and AtomicCards hold: checked
            # 2026-09-30
            r"(Legacy|Modern|Pauper|Pioneer|Standard|Vintage)(Atomic)?\..*",
            # listed, but not served: HTTP 404 on 2026-09-29 and 2026-10-21
            r"ReferralMap\..*",
        )
    )
)

# url -> body, or None for 404
Fetch = Callable[[str], bytes | None]
# url, dest -> bytes, or None for 404
Download = Callable[[str, Path, net.Progress | None], int | None]
# net.fetch_new
Watcher = Callable[..., net.Fetched | None]


@dataclass
class Snapshot:
    """What a sync of AllPrices found and kept."""

    # MTGJSON's latest build.
    day: date
    # Files kept this run: HISTORY.
    kept: list[str] = field(default_factory=list)


def _get(url: str) -> bytes | None:
    return net.get(url)


def _download(url: str, dest: Path, progress: net.Progress | None = None) -> int | None:
    return net.download(url, dest, progress=progress)


def daily_dir() -> Path:
    """Return where AllPricesToday is, as the sync kept it a day before."""
    return data_dir() / "mtgjson" / "daily"


def history_dir() -> Path:
    """Return where each AllPrices kept is, by the last of its 90 days."""
    return data_dir() / "mtgjson" / "90-days"


def lists_dir(name: str = LIST) -> Path:
    """Return where one file's lists are kept: AllPricesToday's by default."""
    return data_dir() / STORE / "lists" / name


def kept_days(folder: Path) -> list[date]:
    """Return the days of the <day>.json.xz files in folder, oldest first."""
    days = []
    for path in folder.glob("*.json.xz"):
        with suppress(ValueError):
            days.append(date.fromisoformat(path.name.removesuffix(".json.xz")))
    return sorted(days)


def covered(daily: list[date], history: list[date]) -> set[date]:
    """Return every day a kept file has prices for.

    That is each daily file's (or build's) day, and each AllPrices file's 90.
    """
    days = set(daily)
    for last in history:
        days.update(last - timedelta(n) for n in range(WINDOW))
    return days


def build_day(fetch: Fetch = _get) -> date:
    """Return the date of MTGJSON's latest build, from Meta.json."""
    body = fetch(f"{BASE}/Meta.json")
    if body is None:
        raise net.FetchError("Meta.json: HTTP 404")
    try:
        return date.fromisoformat(json.loads(body)["data"]["date"])
    except (ValueError, KeyError, TypeError, RecursionError) as e:
        raise net.FetchError("Meta.json: not the expected JSON") from e


def _expected(fetch: Fetch, name: str) -> str | None:
    """Return the SHA-256 name's .sha256 gives it; None if it gives none.

    See riffle.sources.mtgjson.published.
    """
    digest = fetch(f"{BASE}/{name}.sha256")
    if digest is None:
        raise net.FetchError(f"{name}.sha256: HTTP 404")
    return published(digest)


def _meta(head: bytes, name: str) -> tuple[date, str]:
    """Return the date and version in a price file's meta, from its first bytes."""
    found = META.match(head)
    try:
        if found is None:
            raise ValueError("no meta first")
        meta = json.loads(found.group(1))
        version = meta["version"]
        if not isinstance(version, str):
            raise TypeError("version")
        return date.fromisoformat(meta["date"]), version
    except (ValueError, KeyError, TypeError) as e:
        raise net.FetchError(f"{name}: not the expected JSON") from e


def _unpacked(path: Path, name: str, most: int, keep: bool = True) -> bytes:
    """Return an xz file unpacked whole, or its first bytes when not keep.

    It's first unpacked to its end without keeping what it unpacks to
    (riffle.sources.bodies.xz_problem), so one that isn't whole xz, or unpacks past
    most, is refused with memory far under most.

    Raises:
        net.FetchError: It isn't xz, is cut off, or unpacks past most.
    """
    data = path.read_bytes()
    problem = bodies.xz_problem(data, most)
    if problem:
        raise net.FetchError(f"{name}: {problem}")
    unpacker = lzma.LZMADecompressor(format=lzma.FORMAT_XZ)
    return unpacker.decompress(data) if keep else unpacker.decompress(data, 512)


def _keep(
    name: str, folder: Path, fetch: Fetch, download: Download, step: Step, now: datetime
) -> tuple[date, bool]:
    """Download name, check it against its .sha256, and keep it as folder/<day>.json.xz.

    <day> is the date inside. A copy that fails is set aside once its bytes
    (riffle.watch.watching.broken_logged: the sync keeps no ETag).

    Returns:
        That day, and whether the file is new.
    """
    url = f"{BASE}/{name}"
    expected = _expected(fetch, name)
    folder.mkdir(parents=True, exist_ok=True)
    # Checked before it's kept.
    fresh = folder / f"{name}.new"
    try:
        if download(url, fresh, step.update) is None:
            raise net.FetchError(f"{name}: HTTP 404")
        try:
            if hashing.sha256(fresh) != expected:
                raise net.FetchError(
                    f"{name} doesn't match its .sha256; MTGJSON may be mid-update"
                )
            day, _ = _meta(_unpacked(fresh, name, MAX_FILE, keep=False), name)
        except net.FetchError as e:
            raise watching.broken_logged(
                STORE, name, None, fresh, name, now, str(e)
            ) from e
        dest = folder / f"{day.isoformat()}.json.xz"
        if dest.exists():
            return day, False
        fresh.replace(dest)
        return day, True
    finally:
        fresh.unlink(missing_ok=True)


def _mb(path: Path) -> str:
    return f"{path.stat().st_size / 1e6:,.1f} MB"


def snapshot(
    fetch: Fetch = _get,
    download: Download = _download,
    tracker: Tracker = SILENT,
    clock: Callable[[], datetime] = times.now,
) -> Snapshot | None:
    """Keep AllPrices when a day in its window has no prices kept (see REFILL).

    It holds the store's lock.

    A step on the tracker only when it's asked for, or when Meta.json, which says
    MTGJSON's latest day, can't be read (None then). A failure is reported on its step
    and keeps nothing, so the next run tries again. A run that finds the lock held by a
    watch asks nothing (None).
    """
    with watching.held(STORE, clock) as mine:
        if mine:
            return _snapshot(fetch, download, tracker, clock())
        tracker.step("MTGJSON 90 days").ok(
            "another run is asking MTGJSON; asked again next run"
        )
        return None


def _snapshot(
    fetch: Fetch, download: Download, tracker: Tracker, now: datetime
) -> Snapshot | None:
    """Keep AllPrices when a day in its window has no prices kept (snapshot)."""
    step = tracker.step("MTGJSON 90 days", unit="bytes")
    try:
        day = build_day(fetch)
    except net.FetchError as e:
        step.fail(str(e))
        return None
    snap = Snapshot(day=day)
    history = kept_days(history_dir())
    have = covered(kept_days(daily_dir()) + watching.days(STORE, LIST), history)
    missing = [
        day - timedelta(n) for n in range(1, WINDOW) if day - timedelta(n) not in have
    ]
    if not missing or (history and (day - history[-1]).days < REFILL):
        step.drop()
        return snap
    try:
        last, new = _keep(HISTORY, history_dir(), fetch, download, step, now)
    except (net.FetchError, OSError) as e:
        step.fail(str(e))
    else:
        if new:
            snap.kept.append(HISTORY)
            step.ok(
                f"kept the 90 days to {last}, "
                f"{_mb(history_dir() / f'{last.isoformat()}.json.xz')}"
            )
        else:
            step.ok(f"already have the 90 days to {last}")
    return snap


def _unknown(head: bytes) -> bool:
    """Say no build is known from its first bytes.

    They are xz: whether it's kept shows only in its Last-Modified.
    """
    return False


def bound(file: File) -> int:
    """Return a file's unpacking limit: GROWTH times its last list kept, else MAX_FILE.

    Its last list's size comes from the store's log, newest first.
    """
    for entry in watching.back(STORE):
        size = entry.get("size")
        if (
            entry.get("list") == file.list
            and entry.get("result") == "kept"
            and isinstance(size, int)
        ):
            return GROWTH * size
    return MAX_FILE


def _checked(
    file: File, fresh: Path, got: net.Fetched, get: Fetch, now: datetime
) -> bytes:
    """Return a file fetched whole as its list, checked.

    It's checked against its .sha256, unpacked to its end, and its meta read when it has
    one (JSON starting with its meta).

    Raises:
        watching.Broken: It isn't what it should be; it's set aside once per build.
    """
    publish = runs.name(got.modified) if got.modified else got.etag
    why = ""
    if file.sha256 and hashing.sha256(fresh) != _expected(get, file.path):
        why = f"{file.path} doesn't match its .sha256; MTGJSON may be mid-update"
    else:
        try:
            data = (
                _unpacked(fresh, file.path, bound(file))
                if file.path.endswith(".xz")
                else fresh.read_bytes()
            )
            if file.path.endswith(".json"):
                json.loads(data)
            if file.meta:
                _meta(data[:512], file.path)
            return data
        except net.FetchError as e:
            why = str(e)
        except (ValueError, RecursionError):
            why = f"{file.path}: not the expected JSON"
    raise watching.broken(
        STORE, file.list, publish, fresh, file.served, now, why, unpacked=got.unpacked
    )


def _hold(
    path: str, fetch: Watcher, get: Fetch, fresh: Path, now: datetime, step: Step
) -> tuple[str, bool]:
    """Download a new file and set it aside as served, under its Last-Modified (or now).

    It's checked against its .sha256 when MTGJSON serves one. The name is the
    manifest's, so it's quoted to be asked whatever it holds.

    Returns:
        Where it went, and whether it was checked.

    Raises:
        net.FetchError: It can't be held; nothing is kept. So does OSError.
    """
    url = f"{BASE}/{quote(path)}"
    try:
        got = fetch(url, fresh, _unknown, progress=step.update)
        if got is None:
            raise net.FetchError("HTTP 404")
        try:
            digest = get(f"{url}.sha256")
        except net.FetchError as e:
            raise type(e)(f"its .sha256: {e}") from e
        if digest is not None and hashing.sha256(fresh) != published(digest):
            raise net.FetchError("it doesn't match its .sha256")
        where = watching.set_aside(
            STORE, fresh, path.rsplit("/", 1)[-1], got.modified or now
        )
        return where, digest is not None
    finally:
        fresh.unlink(missing_ok=True)


def _hold_new(
    new: list[str], fetch: Watcher, get: Fetch, fresh: Path, now: datetime, step: Step
) -> tuple[dict[str, str], dict[str, str], list[str]]:
    """Hold each new file a manifest lists (_hold) until MTGJSON gives no answer.

    Returns:
        Where each file held went, why each other wasn't held, and what the step says of
        each.
    """
    held: dict[str, str] = {}
    not_held: dict[str, str] = {}
    each = []
    silent = False
    for path in new:
        if silent:
            why = "not asked once MTGJSON gave no answer"
        else:
            try:
                where, checked = _hold(path, fetch, get, fresh, now, step)
            except (net.FetchError, OSError) as e:
                silent, why = isinstance(e, net.NoAnswer), str(e)
            else:
                held[path] = where
                unchecked = "" if checked else " with no .sha256 to check it by"
                each.append(f"{path}, held as {where}{unchecked}")
        if path not in held:
            not_held[path] = why
            each.append(f"{path}, not held: {why}, asked again next build")
    return held, not_held, each


def _sort(
    data: bytes, fetch: Watcher, get: Fetch, fresh: Path, now: datetime, step: Step
) -> tuple[str, dict[str, Any], bool]:
    """Sort the files a new build's manifest lists: kept, left out, or new.

    Kept is FILES, and AllPrices, which the sync keeps; left out is another form of a
    kept file, or LEFT_OUT. Each new one is held (_hold_new).

    Returns:
        What the step says of them, the log entry's facts, and whether all is as it was.
    """
    files = json.loads(data).get("files")
    if not isinstance(files, dict):
        return "its list of files can't be read, so nothing was sorted", {}, False
    kept = {file.path for file in FILES} | {HISTORY}
    new = unruled(files, kept, LEFT_OUT)
    # The manifest never lists itself.
    unlisted = sorted(
        kept.difference(files, (file.path for file in FILES if file.manifest))
    )
    said = [f"{words.count(len(files), 'file')}, {len(kept.intersection(files))} kept"]
    facts: dict[str, Any] = {}
    if unlisted:
        said.append(
            f"it no longer lists {words.count(len(unlisted), 'file')} Riffle keeps: "
            f"{', '.join(unlisted)}"
        )
        facts["unlisted"] = unlisted
    if new:
        held, not_held, each = _hold_new(new, fetch, get, fresh, now, step)
        said.append(
            f"MTGJSON serves {words.count(len(each), 'file')} Riffle has no rule for: "
            f"{'; '.join(each)}"
        )
        facts["unruled"] = new
        if held:
            facts["held"] = held
        if not_held:
            facts["not_held"] = not_held
    if not facts:
        return f"{said[0]}, the rest left out by rule", {}, True
    return "; ".join(said), facts, False


def _file(
    file: File,
    fetch: Watcher,
    get: Fetch,
    tags: dict[str, str],
    now: datetime,
    step: Step,
) -> dict[str, Any]:
    """Ask once for a build file, with the last kept one's ETag; keep its list if new.

    End step saying what came; return the log entry.
    """
    folder = lists_dir(file.list)
    fresh = folder.parent / f"{file.list}.new"
    try:
        fresh.parent.mkdir(parents=True, exist_ok=True)
        got = fetch(
            f"{BASE}/{file.path}",
            fresh,
            _unknown,
            etag=tags.get(file.list),
            progress=step.update,
        )
        if got is None:
            raise net.FetchError(f"{file.path}: HTTP 404")
        if got.status == "unchanged":
            step.ok("no new build since the last one kept")
            return {"result": "unchanged"}
        served = watching.served(fresh, got)
        data = _checked(file, fresh, got, get, now)
        if got.modified is None:
            why = f"{file.path}: no Last-Modified, so no time it was built"
            raise watching.broken(
                STORE,
                file.list,
                got.etag,
                fresh,
                file.served,
                now,
                why,
                unpacked=got.unpacked,
            )
        # A file with no meta: the day it was built, UTC.
        day, version = got.modified.date(), None
        if META.match(data[:512]):
            day, version = _meta(data[:512], file.path)
        facts = (
            {"day": day.isoformat()}
            | ({"version": version} if version else {})
            | served
        )
        stamp, built = runs.name(got.modified), times.shown(got.modified)
        if stamp in runs.kept(folder):
            if got.etag:
                tags[file.list] = got.etag
            said = f"have the build made {built} ({day})"
            return (
                watching.again(
                    STORE,
                    folder,
                    stamp,
                    hashing.sha256(data),
                    fresh,
                    file.served,
                    now,
                    step,
                    said,
                )
                | facts
            )
        # A new manifest is sorted before it's kept: a run cut off while it holds a new
        # file leaves the build to be asked for, and sorted, again.
        sort = (
            _sort(data, fetch, get, folder.parent / "held.new", now, step)
            if file.manifest
            else None
        )
        kept = runs.keep(folder, got.modified, data)
        if got.etag:
            tags[file.list] = got.etag
        note = (
            f"kept the list built {built} ({day}), {watching.size(len(data))}: "
            f"{watching.how(kept)}"
        )
        notes = [note, *kept.notes]
        well = not kept.notes
        if sort is not None:
            said, found, fine = sort
            notes.append(said)
            facts |= found
            well = well and fine
        if well:
            step.ok("; ".join(notes))
        else:
            step.warn("; ".join(notes))
        return watching.record(kept) | facts
    finally:
        fresh.unlink(missing_ok=True)


def watch(
    fetch: Watcher = net.fetch_new,
    get: Fetch = _get,
    tracker: Tracker = SILENT,
    clock: Callable[[], datetime] = times.now,
    always: bool = False,
) -> watching.Watch:
    """Ask for each file of the build (FILES), and keep each that's new (_file).

    Each is asked when riffle.watch.cadence says its next is due, or always (the sync)
    (riffle.watch.watching.many).
    """
    lists = [
        watching.Listed(
            file.list,
            f"MTGJSON {file.label}",
            lists_dir(file.list),
            partial(_file, file, fetch, get),
        )
        for file in FILES
    ]
    return watching.many(STORE, "MTGJSON", lists, tracker, clock, always)
