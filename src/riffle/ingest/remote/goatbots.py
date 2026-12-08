"""Keep MTGO prices from GoatBots: each day's, and its yearly archives for past years.

GoatBots is a large MTGO bot chain beside Cardhoarder (whose prices Scryfall and MTGJSON
carry). It publishes its average sell prices once a day as zipped JSON for anyone's own
project, asking only that a website showing them link to goatbots.com. The zip of
2026-09-28's prices was made 03:15:20 UTC on 2026-09-29 (its Last-Modified); the price
file inside says 05:15:20, Central European local time with no zone.

    https://www.goatbots.com/download/prices/price-history.zip
        the latest day
    https://www.goatbots.com/download/prices/price-history-<year>.zip
        each day of that year
    https://www.goatbots.com/download/prices/card-definitions.zip
        the cards it prices

A zip that doesn't hold what's described below fails its step and says what it held.
Older clients fetch the same names from /download/; that's tried when /download/prices/
answers 404. A price file, price-history-<day>.txt, maps each MTGO catalog ID (a foil
has its own, like Scryfall's mtgo_id and mtgo_foil_id) to its price in tix: {"348":
419.99}. card-definitions.txt maps the same IDs to {"name", "cardset", "rarity",
"foil"}.

Every day's price file and every publish of the card definitions are kept (watch:
`riffle watch goatbots`, each asked when riffle.watch.cadence says its next is due, with
the ETag of the last one kept): the file inside the zip, its own bytes, by the run rule
(riffle.runs), under the zip's Last-Modified. A zip holding more than one price file has
never been seen: the newest is kept as the list, and the zip is set aside whole. A zip
made when one kept was, fetched whole again, is compared with it, and set aside if it
isn't the same. Definitions that aren't whole are set aside once a publish. The yearly
archives are kept as returned, by the sync (snapshot):

    <data_dir>/goatbots/lists/prices/<run>/
        the price files, by the run rule
    <data_dir>/goatbots/lists/cards/<run>/
        the definitions, by the run rule
    <data_dir>/goatbots/watch/<month>.jsonl
        every check; for a list kept, its day, the price file's name, and the zip's
        SHA-256, size and ETag (riffle.watch.watching)
    <data_dir>/goatbots/aside/<zip>-<UTC time>.zip
        a zip with more than one price file, none, no Last-Modified, definitions that
        aren't whole, or a copy of one kept that isn't it
    <data_dir>/goatbots/daily/<day>.zip
        the price zip for <day>, as the sync kept it before
    <data_dir>/goatbots/yearly/<year>.zip
        a year's archive, fetched once the year was over
    <data_dir>/goatbots/yearly/<year>-partial.zip
        this year's, as it stood when first kept
    <data_dir>/goatbots/yearly/<year>-short-<UTC time>.zip
        a whole year's that came short, fetched then
    <data_dir>/goatbots/yearly/<year>.none
        GoatBots had no archive for the year: the day it said so
    <data_dir>/goatbots/card-definitions.zip
        the definitions as the sync kept them before 2026-09-29, each replacing the
        last; left as it is

An empty price file ({}) or empty definitions keep nothing; either is asked for again
next run, and is a warning after seven runs in a row (riffle.ingest.remote._empties).

The yearly archives are the history before Riffle's own: GoatBots keeps only the last
few years, so every year it still has is kept once, newest first, until a year it has
none for, which is asked for again a week later. The sync keeps them holding the store's
lock (riffle.watch.watching.held), as the watch does, so the two never write the store
at once; a sync that finds the watch asking leaves the years to its next run. The
current year's is kept as it stands, and again whole once the year is over: as the
year's only if the whole one runs to Dec 31 and holds every day of the partial, which
stays beside it. One short of that is asked for again next run, a warning after a day of
it, and kept beside the partial when it has a day no archive of the year kept has, so
nothing is lost if the whole one never comes. Nothing here reads the prices back: the
price loader does. Headers, retries, and 429 handling: riffle.net.
"""

import functools
import json
import lzma
import re
import zipfile
import zlib
from collections.abc import Callable
from contextlib import suppress
from dataclasses import dataclass, field
from datetime import date, datetime, timedelta
from pathlib import Path
from typing import Any

from riffle import net, runs, times
from riffle.common import hashing, words
from riffle.common.files import atomic_write
from riffle.config import data_dir
from riffle.ingest.remote import _empties as empties
from riffle.progress import SILENT, Step, Tracker
from riffle.sources import bodies
from riffle.watch import watching

BASES = (
    "https://www.goatbots.com/download/prices",
    "https://www.goatbots.com/download",
)
LATEST = "price-history.zip"
STORE = "goatbots"
# The day's price file, and the card definitions, in the watch log.
LIST = "prices"
CARDS = "cards"
# What the watch asks for, prices first.
LISTS = (LIST, CARDS)
DEFINITIONS = "card-definitions.zip"
# The file inside it.
DEFINED = "card-definitions.txt"
# GoatBots began trading; no archive can be older.
FIRST_YEAR = 2012
# A year GoatBots had no archive for is asked for again this often.
RETRY_NONE = timedelta(days=7)
# Bytes a file in a zip may unpack to; a price file is about 2 MB.
MAX_ENTRY = 256 << 20
PRICE_FILE = re.compile(r"price-history-(\d{4}-\d{2}-\d{2})\.txt")
# What reading a corrupt or unexpected zip raises: bad structure, bad data, an entry cut
# short, a compression method or encryption zipfile can't read (NotImplementedError,
# RuntimeError), a bad name or size (ValueError).
DAMAGED = (
    zipfile.BadZipFile,
    zlib.error,
    lzma.LZMAError,
    EOFError,
    NotImplementedError,
    RuntimeError,
    ValueError,
)

# url, dest -> bytes, or None for 404
Download = Callable[[str, Path, net.Progress | None], int | None]
# net.fetch_new
Watcher = Callable[..., net.Fetched | None]


@dataclass
class Snapshot:
    """What a sync of the yearly archives found and kept."""

    # The newest day whose prices are kept.
    day: date | None = None
    # Files kept this run, relative to goatbots/.
    kept: list[str] = field(default_factory=list)


def _download(url: str, dest: Path, progress: net.Progress | None = None) -> int | None:
    return net.download(url, dest, accept="application/zip", progress=progress)


def goatbots_dir() -> Path:
    """Return where everything kept from GoatBots is."""
    return data_dir() / "goatbots"


def daily_dir() -> Path:
    """Return where the price zips the sync kept a day before are."""
    return goatbots_dir() / "daily"


def yearly_dir() -> Path:
    """Return where the yearly archives are kept."""
    return goatbots_dir() / "yearly"


def _year_files(year: int) -> tuple[Path, Path, Path]:
    """Return a year's archive kept whole, its partial one, and its .none file."""
    whole, partial, none = (
        yearly_dir() / f"{year}{end}" for end in (".zip", "-partial.zip", ".none")
    )
    return whole, partial, none


def lists_dir(name: str = LIST) -> Path:
    """Return where a list's files are kept, by the run rule: the prices' by default."""
    return goatbots_dir() / "lists" / name


def _fetch(
    name: str, dest: Path, download: Download, progress: net.Progress | None
) -> bool:
    """Fetch name into dest from the first base that has it; False when none does."""
    dest.parent.mkdir(parents=True, exist_ok=True)
    return any(download(f"{base}/{name}", dest, progress) is not None for base in BASES)


def _open(path: Path, name: str) -> zipfile.ZipFile:
    try:
        return zipfile.ZipFile(path)
    except DAMAGED as e:
        raise net.FetchError(f"{name}: not a zip") from e


def _held(zf: zipfile.ZipFile) -> str:
    """Return what a zip holds, for a message: its first few names."""
    names = zf.namelist()
    shown = ", ".join(names[:3]) + (
        f", and {len(names) - 3:,} more" if len(names) > 3 else ""
    )
    return shown or "nothing"


def _read(zf: zipfile.ZipFile, entry: str, name: str) -> bytes:
    """Return a zip's file, read within MAX_ENTRY (riffle.sources.bodies.zip_entry).

    Raises:
        net.FetchError: It's too big to be what it claims, or damaged.
    """
    body = bodies.zip_entry(zf, entry, MAX_ENTRY)
    if isinstance(body, str):
        raise net.FetchError(f"{name}: {body}")
    return body


def _parsed(body: bytes, entry: str, name: str) -> object:
    try:
        return json.loads(body)
    except (ValueError, RecursionError) as e:
        raise net.FetchError(f"{name}: {entry} isn't the expected JSON") from e


def price_days(zf: zipfile.ZipFile) -> dict[date, str]:
    """Return day -> the price file for it, from the names in a price zip."""
    days = {}
    for entry in zf.namelist():
        found = PRICE_FILE.fullmatch(entry.rsplit("/", 1)[-1])
        if found:
            with suppress(ValueError):
                days[date.fromisoformat(found.group(1))] = entry
    return days


def _prices(body: bytes, entry: str) -> int:
    """Return how many prices a price file has, checked: MTGO IDs and prices in tix."""
    doc = _parsed(body, entry, LATEST)
    if not isinstance(doc, dict) or not all(
        isinstance(v, int | float) and not isinstance(v, bool) for v in doc.values()
    ):
        raise net.FetchError(f"{LATEST}: {entry} isn't MTGO IDs and prices")
    return len(doc)


def newest_day() -> date | None:
    """Return the newest day with prices kept: in a run, or a daily zip kept before."""
    days = watching.days(STORE, LIST)
    for path in daily_dir().glob("*.zip"):
        with suppress(ValueError):
            days.append(date.fromisoformat(path.stem))
    return max(days, default=None)


def _archive(
    year: int, fresh: Path, download: Download, step: Step
) -> set[date] | None:
    """Fetch a year's archive into fresh, checked: a zip of its days, each intact.

    Returns:
        Its days, or None when GoatBots has no archive for the year.
    """
    name = f"price-history-{year}.zip"
    if not _fetch(name, fresh, download, step.update):
        return None
    with _open(fresh, name) as zf:
        days = {day for day in price_days(zf) if day.year == year}
        if not days:
            raise net.FetchError(
                f"{name}: no price-history-{year}-<month>-<day>.txt in it, only "
                f"{_held(zf)}"
            )
        # Each file's size is checked before any is unpacked, so no file unpacks past
        # MAX_ENTRY.
        damage = bodies.zip_damage(zf, MAX_ENTRY)
        if damage:
            raise net.FetchError(f"{name}: {damage}")
    return days


def _lacks(year: int, days: set[date], partial: Path) -> list[date]:
    """Return what a whole year's archive lacks.

    That is Dec 31, and any day of the partial one kept.
    """
    wanted = {date(year, 12, 31)}
    if partial.exists():
        with _open(partial, partial.name) as zf:
            wanted |= {day for day in price_days(zf) if day.year == year}
    return sorted(wanted - days)


def _year_days(year: int) -> set[date]:
    """Return every day of year its kept partial and short archives hold."""
    days: set[date] = set()
    for path in yearly_dir().glob(f"{year}-*.zip"):
        with _open(path, path.name) as zf:
            days |= {day for day in price_days(zf) if day.year == year}
    return days


def _short(
    year: int,
    days: set[date],
    lacks: list[date],
    fresh: Path,
    snap: Snapshot,
    step: Step,
    now: datetime,
) -> None:
    """End step for a whole year that lacks days, which isn't the year's.

    It's asked for again next run, a warning after empties.WARN_AFTER of it. When it has
    a day no kept archive of the year has, it's kept beside them, named by its fetch
    time (riffle.watch.watching.claim), so nothing is lost if the whole one never comes.
    """
    shown = ", ".join(day.isoformat() for day in lacks[:3])
    if len(lacks) > 3:
        shown += f", and {words.count(len(lacks) - 3, 'more day')}"
    new = days - _year_days(year)
    if new:
        dest = watching.claim(yearly_dir(), f"{year}-short", ".zip", now)
        watching.put(fresh, dest)
        snap.kept.append(f"yearly/{dest.name}")
        kept = f"kept as {dest.name} for {words.count(len(new), 'day')} not kept before"
    else:
        kept = "no day in it not kept before"
    note = f"lacks {shown}; {kept}; the whole year asked again next run"
    seen = empties.record(f"goatbots/{year}", "short", now)
    if seen.warns:
        step.warn(f"{note} ({seen.runs} runs in a row, since {seen.first.date()})")
    else:
        step.ok(note)


def _none_since(path: Path) -> date | None:
    """Return the day GoatBots last had no archive for a year, as its .none file says.

    None for one written before the day was, whose year is then asked for again at once:
    a file's own time isn't taken for the day GoatBots answered.
    """
    try:
        return date.fromisoformat(path.read_text(encoding="utf-8").strip())
    except ValueError:
        return None


def _year(
    year: int,
    latest: date,
    snap: Snapshot,
    download: Download,
    step: Step,
    now: datetime,
) -> bool:
    """Keep a year's archive as its own step; say if the walk goes on to older years.

    A copy fetched whole that fails its check is set aside once its bytes
    (riffle.watch.watching.broken_logged: the sync keeps no ETag).
    """
    whole, partial, none = _year_files(year)
    dest = partial if year == latest.year else whole
    fresh = dest.with_name(f"{dest.name}.new")
    try:
        try:
            days = _archive(year, fresh, download, step)
        except net.FetchError as e:
            # Not fetched whole: nothing to set aside.
            if not fresh.exists():
                raise
            name = f"price-history-{year}.zip"
            raise watching.broken_logged(
                STORE, name, None, fresh, name, now, str(e)
            ) from e
        if days is None:
            # Early January: nothing archived yet this year.
            if year == latest.year:
                step.drop()
                return True
            # It had one when this year was the current one.
            if partial.exists():
                raise net.FetchError(
                    f"price-history-{year}.zip: HTTP 404, though a partial one is kept"
                )
            today = now.date()
            atomic_write(none, f"{today}\n")
            step.ok(f"none from GoatBots; asked again from {today + RETRY_NONE}")
            return False
        if dest == whole and (lacks := _lacks(year, days, partial)):
            _short(year, days, lacks, fresh, snap, step, now)
            return True
        fresh.replace(dest)
    finally:
        fresh.unlink(missing_ok=True)
    empties.clear(f"goatbots/{year}", now)
    none.unlink(missing_ok=True)
    snap.kept.append(f"yearly/{dest.name}")
    step.ok(
        f"kept {words.count(len(days), 'day')}, {dest.stat().st_size / 1e6:,.1f} MB"
    )
    return True


def _waits(none: Path, today: date) -> bool:
    """Say whether a year GoatBots had no archive for still waits.

    It waits until RETRY_NONE after GoatBots said so.
    """
    since = _none_since(none) if none.exists() else None
    return since is not None and today < since + RETRY_NONE


def _years(
    latest: date, snap: Snapshot, download: Download, tracker: Tracker, now: datetime
) -> None:
    """Keep yearly archives GoatBots has and Riffle lacks, newest first, each a step.

    A failed one stops the walk; the next run starts again from it. So does a year
    GoatBots had none for, until it's asked for again a week later.
    """
    for year in range(latest.year, FIRST_YEAR - 1, -1):
        whole, partial, none = _year_files(year)
        kept = whole.exists() or (year == latest.year and partial.exists())
        if not kept:
            if _waits(none, now.date()):
                return
            step = tracker.step(f"GoatBots {year}", unit="bytes")
            try:
                if not _year(year, latest, snap, download, step, now):
                    return
            except (net.FetchError, OSError) as e:
                step.fail(str(e))
                return


def snapshot(
    download: Download = _download,
    tracker: Tracker = SILENT,
    today: date | None = None,
    clock: Callable[[], datetime] = times.now,
) -> Snapshot:
    """Keep each yearly archive not yet kept as a tracker step, under the store's lock.

    A failure is reported on its step and keeps nothing, so the next run tries again. A
    run that finds the lock held by a watch asks nothing. today stands in for the newest
    day when no day is kept.
    """
    snap = Snapshot(day=newest_day())
    now = clock()
    with watching.held(STORE, clock) as mine:
        if mine:
            _years(snap.day or today or now.date(), snap, download, tracker, now)
        else:
            tracker.step("GoatBots years").ok(
                "another run is asking GoatBots; asked again next run"
            )
    return snap


def _newest(path: Path) -> tuple[dict[date, str], bytes]:
    """Return the price files in a latest-prices zip by day, and the newest one's bytes.

    The zip's own time for the file is left out: it names no zone, and the zip's
    Last-Modified already says when it was made.
    """
    with _open(path, LATEST) as zf:
        days = price_days(zf)
        if not days:
            raise net.FetchError(
                f"{LATEST}: no price-history-<day>.txt in it, only {_held(zf)}"
            )
        entry = days[max(days)]
        return days, _read(zf, entry, LATEST)


def _extra_days(
    fresh: Path, days: dict[date, str], now: datetime
) -> tuple[dict[str, Any], list[str]]:
    """Set a price zip of more than one day aside whole, and describe its extra days.

    Returns:
        The log entry's facts (its days, and where it was set aside) and the step's
        note; none for a zip of one day, or the definitions (no days).
    """
    if len(days) <= 1:
        return {}, []
    facts = {
        "days": sorted(day.isoformat() for day in days),
        "aside": watching.set_aside(STORE, fresh, LATEST, now),
    }
    latest = max(days)
    others = ", ".join(sorted(day.isoformat() for day in days if day != latest))
    return facts, [f"the zip also held {others}; set aside whole as {facts['aside']}"]


def _unknown(head: bytes) -> bool:
    """Say no zip is known from its first bytes.

    They don't say which day it holds: whether it's kept shows only in its
    Last-Modified.
    """
    return False


def _ask(
    fetch: Watcher, name: str, fresh: Path, etag: str | None, step: Step
) -> net.Fetched:
    """Ask once for name from the first base having it, with the last kept ETag."""
    fresh.parent.mkdir(parents=True, exist_ok=True)
    for base in BASES:
        got = fetch(
            f"{base}/{name}",
            fresh,
            _unknown,
            etag=etag,
            accept="application/zip",
            progress=step.update,
        )
        if got is not None:
            return got
    raise net.FetchError(f"{name}: HTTP 404")


def _publish(got: net.Fetched) -> str | None:
    """Return what names a zip's publish, for a copy set aside once: stamp or ETag."""
    return runs.name(got.modified) if got.modified else got.etag


def _defined(path: Path) -> tuple[bytes, int]:
    """Return a definitions zip's definitions file, checked, and how many cards it has.

    It's checked to be MTGO IDs and cards.

    Raises:
        net.FetchError: The zip isn't that.
    """
    with _open(path, DEFINITIONS) as zf:
        if DEFINED not in zf.namelist():
            raise net.FetchError(f"{DEFINITIONS}: no {DEFINED} in it, only {_held(zf)}")
        body = _read(zf, DEFINED, DEFINITIONS)
    doc = _parsed(body, DEFINED, DEFINITIONS)
    if not isinstance(doc, dict) or not all(
        isinstance(v, dict) and "name" in v for v in doc.values()
    ):
        raise net.FetchError(f"{DEFINITIONS}: {DEFINED} isn't MTGO IDs and cards")
    return body, len(doc)


def _contents(name: str, fresh: Path) -> tuple[dict[date, str], bytes, int]:
    """Return what a zip of one list (LIST or CARDS) holds, checked.

    Returns:
        The price files by day (none for the definitions), the file kept from it (the
        newest price file, or the definitions), and how many prices or cards that has.

    Raises:
        net.FetchError: The zip isn't what it should be.
    """
    if name == LIST:
        days, body = _newest(fresh)
        return days, body, _prices(body, days[max(days)])
    body, n = _defined(fresh)
    return {}, body, n


def _described(days: dict[date, str], modified: datetime) -> tuple[str, dict[str, Any]]:
    """Return what a step calls a list made at modified, and its log entry's day.

    A price list (days) is its newest day's, with that day's price file; the definitions
    are their zip's day.
    """
    made = times.shown(modified)
    if days:
        day = max(days)
        return f"{day}'s list, made {made}", {
            "day": day.isoformat(),
            "entry": days[day],
        }
    return f"the definitions made {made}", {"day": modified.date().isoformat()}


def _collect(
    name: str, fetch: Watcher, tags: dict[str, str], now: datetime, step: Step
) -> dict[str, Any]:
    """Ask once for the latest price zip (LIST) or definitions (CARDS); keep it if new.

    It's asked with the ETag of the last one kept; end step saying what came, and return
    the log entry. A price zip keeps its newest price file, the definitions their file,
    by the run rule under the zip's Last-Modified. A zip made when one kept was is
    compared with it (riffle.watch.watching.again). A zip that isn't whole is set aside
    once per publish.
    """
    prices = name == LIST
    archive = LATEST if prices else DEFINITIONS
    unchanged = (
        "no new list since the last one kept"
        if prices
        else "no new definitions since the last kept"
    )
    empty = "empty price file" if prices else "empty card definitions"
    folder = lists_dir(name)
    fresh = folder.parent / f"{name}.new"
    try:
        got = _ask(fetch, archive, fresh, tags.get(name), step)
        if got.status == "unchanged":
            step.ok(unchanged)
            return {"result": "unchanged"}
        served = watching.served(fresh, got)
        try:
            days, body, n = _contents(name, fresh)
        except net.FetchError as e:
            raise watching.broken(
                STORE,
                name,
                _publish(got),
                fresh,
                archive,
                now,
                str(e),
                unpacked=got.unpacked,
            ) from e
        if not n:
            empties.report(step, f"{STORE}/{name}", empty, now)
            return {"result": "empty"}
        empties.clear(f"{STORE}/{name}", now)
        if got.modified is None:
            what = "it was" if prices else "they were"
            why = f"{archive}: no Last-Modified, so no time {what} made"
            raise watching.broken(
                STORE,
                name,
                _publish(got),
                fresh,
                archive,
                now,
                why,
                unpacked=got.unpacked,
            )
        description, facts = _described(days, got.modified)
        facts |= served
        stamp = runs.name(got.modified)
        if stamp in runs.kept(folder):
            if got.etag:
                tags[name] = got.etag
            sha256 = hashing.sha256(body)
            result = watching.again(
                STORE,
                folder,
                stamp,
                sha256,
                fresh,
                archive,
                now,
                step,
                f"have {description}",
            )
            # Known price entries keep their original short log shape.
            return result if prices else result | facts
        kept = runs.keep(folder, got.modified, body)
        if got.etag:
            tags[name] = got.etag
        extra, notes = _extra_days(fresh, days, now)
        notes = [*kept.notes, *notes]
        note = (
            f"kept {description}, {words.count(n, 'price' if prices else 'card')}: "
            f"{watching.how(kept)}"
        )
        watching.end(step, note, notes)
        return watching.record(kept) | facts | extra
    finally:
        fresh.unlink(missing_ok=True)


def watch(
    fetch: Watcher = net.fetch_new,
    tracker: Tracker = SILENT,
    clock: Callable[[], datetime] = times.now,
    always: bool = False,
) -> watching.Watch:
    """Ask for the latest price zip and card definitions; keep each new one (_collect).

    Each is asked when riffle.watch.cadence says its next is due, or always (the sync)
    (riffle.watch.watching.many).
    """
    prices, cards = (
        functools.partial(_collect, LIST, fetch),
        functools.partial(_collect, CARDS, fetch),
    )
    every = {
        LIST: watching.Listed(LIST, "GoatBots prices", lists_dir(), prices),
        CARDS: watching.Listed(
            CARDS, "GoatBots cards", lists_dir(CARDS), cards, noun="definitions list"
        ),
    }
    return watching.many(
        STORE, "GoatBots", [every[name] for name in LISTS], tracker, clock, always
    )
