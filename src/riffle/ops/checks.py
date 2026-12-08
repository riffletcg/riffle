"""Check that every price file Riffle keeps is dated as it should be.

Each file is kept under the day its own stamp says, and made no later than it was
fetched. Read-only: each file's first bytes (every byte of a store's watched lists, to
hash them), and when it was fetched (the time in the gzip header of a file Riffle
gzipped, the file's own time otherwise). `riffle check` runs them all.

    Card Kingdom, Mana Pool
        each list kept a day under the day of its created_at or as_of, and each list
        kept since (riffle.runs) with the file its log names, by the file's SHA-256, a
        base's second copy too; every list made no later than its fetch. Card Kingdom's
        created_at names no zone: read as Pacific time, a list made after its fetch
        means Card Kingdom's clock isn't Pacific. The lists set aside are counted, and
        each list's usual gap is noted, and whether it's late by its own learned margin
        (riffle.watch.lateness).
    Cardmarket
        each guide kept a day under the day of its createdAt, and each kept since in its
        runs as its log says; every guide made before its fetch, and each game's
        lateness (riffle.watch.lateness)
    MTGJSON
        each file kept a day named by the date in its meta, no later than its fetch;
        each build kept since in its runs as its log says, made before its fetch; the
        files set aside counted; its lateness
    GoatBots
        each day's zip holds that day's price file, no later than its fetch; each price
        file kept since in its runs as its log says, made before its fetch; the zips set
        aside counted; its lateness; each whole year's archive runs to Dec 31
    tcgcsv
        each day's last-updated.txt is that day's, from before its fetch, and no set
        under it from a later refresh (by its Last-Modified); each game kept in its runs
        as its kept.json says. Games not finished are noted: tcgcsv's day passed, or
        it's being fetched. And its lateness.
    Scryfall
        no day's prices kept before that day began (UTC); each bulk type's lateness,
        from its publishes kept or found the same as one kept
"""

import gzip
import json
import lzma
import re
import zipfile
from collections import Counter
from collections.abc import Callable
from dataclasses import dataclass, field
from datetime import UTC, date, datetime, timedelta
from pathlib import Path
from typing import Any

from riffle import runs, times
from riffle.common.tracker import elapsed
from riffle.config import data_dir
from riffle.ingest.remote import (
    cardmarket,
    goatbots,
    mtgjson,
    pricelists,
    scryfall,
    tcgcsv,
)
from riffle.ops import joblogs
from riffle.runs import zstd
from riffle.watch import lateness, watching

SLACK = pricelists.SLACK
MTGJSON_DATE = re.compile(rb'"date"\s*:\s*"(\d{4}-\d{2}-\d{2})"')
TCGCSV_SET = re.compile(
    rb'^\{"groupId": (\d+), "fetched": "[^"]*", "lastModified": "([^"]+)"', re.MULTILINE
)
# How many unfinished games, missing days, or short days are named; the rest are
# counted.
SHOWN = 5
DAY = timedelta(days=1)


@dataclass
class Report:
    """One source's check: what it kept, what's wrong with it, and notes on the rest."""

    source: str
    what: str
    """What a file is: "list", "guide", "day"."""
    files: int = 0
    days: set[str] = field(default_factory=set)
    problems: list[str] = field(default_factory=list)
    """Each "<file>: what's wrong"."""
    notes: list[str] = field(default_factory=list)
    kept: dict[str, Counter[str]] = field(default_factory=dict)
    """How many were kept, by row and ISO day, for riffle status."""
    late: bool = False
    """Whether a list is late by its own margin (riffle.watch.lateness)."""
    short: list[str] = field(default_factory=list)
    """Each list's days kept short of its usual count."""

    def tally(self, day: str, row: str = "") -> None:
        """Count one more kept on day, in its own row if a source has more than one."""
        self.kept.setdefault(row, Counter())[day] += 1

    def summary(self) -> str:
        """Say what was kept, then what's wrong, days with nothing kept, and short days.

        It says all right if there are none. A day lost isn't counted wrong: it can't be
        fetched again, so it would fail every check from then on.
        """
        count = f"{self.files:,} {self.what}{'s' * (self.files != 1)}"
        if self.days and len(self.days) != self.files:
            count += f" over {len(self.days):,} day{'s' * (len(self.days) != 1)}"
        found = [f"{len(self.problems)} wrong"] if self.problems else []
        for row, days in sorted(self.kept.items()):
            lost = missing(days)
            if lost:
                said = (
                    f"{len(lost)} day{'s' * (len(lost) != 1)} with nothing kept "
                    f"({_first(lost)})"
                )
                found.append(f"{row}: {said}" if row else said)
        found += self.short
        return (
            f"{count}: {'; '.join(found) or 'all right'}"
            if self.files
            else "nothing kept yet"
        )


def missing(days: Counter[str]) -> list[str]:
    """Return the days with nothing kept between the first and the last with something.

    They come oldest first: what riffle check names and riffle status draws as a gap.
    """
    kept = sorted(day for day, n in days.items() if n)
    if len(kept) < 2:
        return []
    have, day, last = (
        set(kept),
        date.fromisoformat(kept[0]) + DAY,
        date.fromisoformat(kept[-1]),
    )
    out = []
    while day < last:
        if day.isoformat() not in have:
            out.append(day.isoformat())
        day += DAY
    return out


def _first(named: list[str]) -> str:
    """Name the first SHOWN, and say how many more."""
    more = len(named) - SHOWN
    return ", ".join(named[:SHOWN]) + (f", and {more} more" if more > 0 else "")


def _rel(path: Path) -> str:
    return path.relative_to(data_dir()).as_posix()


def _day(name: str) -> date | None:
    try:
        return date.fromisoformat(name)
    except ValueError:
        return None


def _file_time(path: Path) -> datetime:
    return datetime.fromtimestamp(path.stat().st_mtime, UTC)


def _made_late(rep: Report, path: Path, made: datetime, got: datetime | None) -> None:
    """Note a file made after it was fetched, or with no fetch time to tell."""
    if got is None:
        rep.problems.append(f"{_rel(path)}: no time it was fetched")
    elif made - got > SLACK:
        rep.problems.append(
            f"{_rel(path)}: made {times.shown(made)}, after it was fetched at "
            f"{times.shown(got)}"
        )


def _late(verdict: lateness.Verdict, last: datetime) -> str:
    """Say how a late list is late: when its last was made, and the bar it passed."""
    bar = elapsed((verdict.longest * verdict.margin).total_seconds())
    ago = elapsed(verdict.since.total_seconds())
    return (
        f"late: the last was made {times.shown(last)}, {ago} ago, "
        f"past {verdict.margin:.2f} × its longest gap in 30 days ({bar})"
    )


def store(lists: tuple[pricelists.PriceList, ...]) -> Report:
    """Check a store's kept lists: each under its own day, made before its fetch."""
    first = lists[0]
    rep = Report(first.label.rsplit(" ", 1)[0], "list")
    root = data_dir() / first.store
    named = {plist.name: plist for plist in lists}
    ages = []
    for path in sorted((root / "daily").glob("*/*.json.gz")):
        plist = named.get(path.name.removesuffix(".json.gz"))
        if plist is not None:
            age = _store_list(rep, path, plist)
            if age is not None:
                ages.append(age)
    if ages:
        span = elapsed(min(ages).total_seconds())
        if len(ages) > 1:
            span += f" to {elapsed(max(ages).total_seconds())}"
        rep.notes.append(
            f"read as {first.zone_name}, each list was made {span} before it was "
            "fetched"
        )
    _watched(rep, lists)
    aside = sorted((root / "aside").glob("*.json.gz"))
    if aside:
        rep.notes.append(
            f"{len(aside)} set aside in {first.store}/aside, not as any day's"
        )
    return rep


def _store_list(
    rep: Report, path: Path, plist: pricelists.PriceList
) -> timedelta | None:
    """Check one of a store's kept lists: under its own day, made before its fetch.

    Returns:
        How long before its fetch the list was made, or None if that can't be told or is
        wrong.
    """
    rep.files += 1
    rep.days.add(path.parent.name)
    rep.tally(path.parent.name)
    made = pricelists.kept_made(path, plist)
    if made is None:
        rep.problems.append(f"{_rel(path)}: no readable {plist.stamp}")
        return None
    day = pricelists.day_of(made, plist)
    if day.isoformat() != path.parent.name:
        rep.problems.append(
            f"{_rel(path)}: made on {day}, kept under {path.parent.name}"
        )
    got = pricelists.fetched(path)
    if got is None:
        rep.problems.append(f"{_rel(path)}: no time it was fetched")
    elif made - got > SLACK:
        stamp = made.astimezone(plist.zone).strftime("%Y-%m-%d %H:%M:%S")
        rep.problems.append(
            f"{_rel(path)}: its {plist.stamp} {stamp}, read as {plist.zone_name}, is "
            f"{times.shown(made)}, after it was fetched at {times.shown(got)}: "
            f"{rep.source}'s clock isn't {plist.zone_name}"
        )
    else:
        return got - made
    return None


def _kept_entries(rep: Report, store: str) -> list[tuple[Path, dict[str, Any]]]:
    """Return the lists a store's watch log says it kept, each with the file saying so.

    It reads every month's file, and the one file kept before 2026-10-05 while it's
    still there.
    """
    found = []
    for path in watching.files(store):
        try:
            lines = path.read_text(encoding="utf-8").splitlines()
        except FileNotFoundError:
            lines = []
        for n, line in enumerate(lines, 1):
            try:
                entry = json.loads(line)
            except ValueError:
                rep.problems.append(f"{_rel(path)}: line {n:,} isn't JSON")
            else:
                if isinstance(entry, dict) and entry.get("result") == "kept":
                    found.append((path, entry))
    return found


def _hashed(rep: Report, entry: dict[str, Any]) -> None:
    """Check each of a kept list's files hashes as it did when kept."""
    first = data_dir() / entry["file"]
    files = (
        [first, runs.copies(first.parent)[1]] if entry["kind"] == "base" else [first]
    )
    bad = []
    for path in files:
        if not path.exists():
            bad.append(f"{_rel(path)}: missing")
        elif runs.file_sha256(path) != entry["file_sha256"]:
            bad.append(f"{_rel(path)}: changed since it was kept")
    if len(files) == 2 and len(bad) == 1:
        bad = [
            f"{bad[0]}; its other copy is whole, and the next list kept writes it again"
        ]
    rep.problems += bad


def _watched(rep: Report, lists: tuple[pricelists.PriceList, ...]) -> None:
    """Check a store's lists kept since 2026-09-29.

    Each file is as kept and each list made before its fetch; and each list's usual gap
    is noted, and whether it's late.
    """
    named = {plist.name: plist for plist in lists}
    # How many of each list were kept on each day.
    each: dict[str, Counter[str]] = {plist.name: Counter() for plist in lists}
    for path, entry in _kept_entries(rep, lists[0].store):
        plist = named.get(entry.get("list", ""))
        made, got = runs.parse(entry.get("made", "")), runs.parse(entry.get("at", ""))
        if (
            plist is not None
            and made is not None
            and got is not None
            and "file" in entry
        ):
            day = pricelists.day_of(made, plist).isoformat()
            rep.files += 1
            rep.days.add(day)
            rep.tally(day)
            each[plist.name][day] += 1
            _hashed(rep, entry)
            if made - got > SLACK:
                rep.problems.append(
                    f"{entry['file']}: made {times.shown(made)}, after it was fetched "
                    f"at {times.shown(got)}: {rep.source}'s clock isn't "
                    f"{plist.zone_name}"
                )
        else:
            rep.problems.append(f"{_rel(path)}: an entry it can't read: {entry}")
    for plist in lists:
        _usual_gap(rep, plist, each[plist.name])


def _usual_gap(rep: Report, plist: pricelists.PriceList, kept: Counter[str]) -> None:
    """Note how often a list came lately, and whether it's late, from its own stamps.

    Lateness is judged by riffle.watch.lateness. The days the list was kept short of its
    usual gap are noted too (kept: the watch's lists, by day).
    """
    folder = pricelists.lists_dir(plist)
    made = sorted(filter(None, map(runs.parse, runs.kept(folder))))
    if len(made) < 2:
        return
    n = len(runs.runs(folder))
    said = f"{plist.name}: {len(made):,} kept in {n:,} run{'s' * (n != 1)}"
    verdict = lateness.judge(made, times.now())
    if verdict is None:
        gaps = len(made) - 1
        rep.notes.append(
            f"{said}; lateness judged from {lateness.LEAST_GAPS} gaps, {gaps} so far"
        )
        return
    said += f", one every {elapsed(verdict.usual.total_seconds())} lately"
    _short(rep, plist, kept, verdict.usual)
    if verdict.margin > lateness.MARGIN:
        said += f", its margin {verdict.margin:.2f} from its own gaps"
    if verdict.late:
        said += f"; {_late(verdict, made[-1])}"
    rep.notes.append(said)


def _short(
    rep: Report, plist: pricelists.PriceList, kept: Counter[str], usual: timedelta
) -> None:
    """Note the days a list was kept short of its usual gap.

    These are the whole days, from the day after the list's first to the day before the
    store's today, on which fewer than joblogs.ENOUGH of the lists its usual gap makes a
    day were kept: lists an hourly store published and no running watch asked for, since
    the store serves only its newest.
    """
    if not kept:
        return
    owed, today = round(DAY / usual), pricelists.day_of(times.now(), plist)
    day, short = date.fromisoformat(min(kept)) + DAY, []
    while day < today:
        n = kept.get(day.isoformat(), 0)
        if n < joblogs.ENOUGH * owed:
            short.append(f"{day.isoformat()} ({n})")
        day += DAY
    if short:
        rep.short.append(f"{plist.name}: fewer than {owed} lists on {_first(short)}")


def cardmarket_guides() -> Report:
    """Check each guide and product list is under its createdAt day.

    Each must have been made before its fetch.
    """
    rep = Report("Cardmarket", "list")
    for path in sorted(cardmarket.daily_dir().glob("*/*.json.gz")):
        rep.files += 1
        rep.days.add(path.parent.name)
        rep.tally(path.parent.name)
        made = cardmarket.stamp(path)
        if made is not None:
            if made.date().isoformat() != path.parent.name:
                rep.problems.append(
                    f"{_rel(path)}: made on {made.date()}, kept under "
                    f"{path.parent.name}"
                )
            _made_late(rep, path, made, pricelists.fetched(path))
        else:
            rep.problems.append(f"{_rel(path)}: no readable createdAt")
    _logged(rep, cardmarket.STORE, lambda entry, made: made.date())
    _lateness(
        rep, {game: cardmarket.made(game) for game in cardmarket.games()}, "guide"
    )
    products = {
        f"{game} {kind}": watching.made(cardmarket.products_dir(game, kind))
        for game in cardmarket.games()
        for kind in cardmarket.KINDS
    }
    _lateness(
        rep, {name: kept for name, kept in products.items() if kept}, "product list"
    )
    return rep


def _logged(
    rep: Report, store: str, day: Callable[[dict[str, Any], datetime], date | None]
) -> None:
    """Check each list a store's log says it kept.

    Its files are as kept and it was made before its fetch. Its day is what `day` gives
    from the entry and when the list was made.
    """
    for path, entry in _kept_entries(rep, store):
        made, got = runs.parse(entry.get("made", "")), runs.parse(entry.get("at", ""))
        when = None if made is None else day(entry, made)
        if (
            made is not None
            and got is not None
            and when is not None
            and "file" in entry
        ):
            rep.files += 1
            rep.days.add(when.isoformat())
            rep.tally(when.isoformat())
            _hashed(rep, entry)
            _made_late(rep, data_dir() / entry["file"], made, got)
        else:
            rep.problems.append(f"{_rel(path)}: an entry it can't read: {entry}")


def _lists(rep: Report, store: str, folders: dict[str, Path]) -> None:
    """Check a store watched for lists (riffle.watch.watching.many), each in its folder.

    Each list is kept under the day its log names; the files set aside are counted, and
    whether each list is late is noted.
    """
    _logged(rep, store, lambda entry, made: _day(str(entry.get("day", ""))))
    aside = [
        path for path in (data_dir() / store / "aside").glob("*") if path.is_file()
    ]
    if aside:
        rep.notes.append(
            f"{len(aside)} set aside in {store}/aside, not kept as any list"
        )
    made = {name: watching.made(folder) for name, folder in folders.items()}
    _lateness(rep, {name: kept for name, kept in made.items() if kept}, "list")


def _lateness(rep: Report, lists: dict[str, list[datetime]], what: str) -> None:
    """Note whether each list is late by its own margin (riffle.watch.lateness).

    It judges from when each list was made: a note for each one late, and one for the
    rest.
    """
    waiting, judged = [], []
    for name, made in lists.items():
        if len(made) >= 2:
            verdict = lateness.judge(made, times.now())
            if verdict is None:
                waiting.append(len(made) - 1)
            else:
                judged.append(verdict)
                rep.late |= verdict.late
                if verdict.late:
                    who = f"{name}: " if len(lists) > 1 else ""
                    rep.notes.append(who + _late(verdict, made[-1]))
    if waiting:
        fewest = f"{min(waiting)} so far" + (
            " at the fewest" if len(waiting) > 1 else ""
        )
        many = (
            f"{len(waiting)} {what}{'s' * (len(waiting) != 1)}: "
            if len(lists) > 1
            else ""
        )
        rep.notes.append(
            f"{many}lateness judged from {lateness.LEAST_GAPS} gaps, {fewest}"
        )
    if len(lists) > 1 and judged:
        rep.notes.append(
            f"{len(judged)} {what}{'s' * (len(judged) != 1)} judged for lateness"
        )
    elif judged and not judged[0].late:
        rep.notes.append(f"one every {elapsed(judged[0].usual.total_seconds())} lately")


def _mtgjson_day(path: Path) -> date | None:
    try:
        with lzma.open(path) as f:
            found = MTGJSON_DATE.search(f.read(512))
    except (OSError, EOFError, lzma.LZMAError):
        return None
    return _day(found.group(1).decode()) if found else None


def mtgjson_files() -> Report:
    """Check each MTGJSON file is named by its meta's date, no later than its fetch."""
    rep = Report("MTGJSON", "file")
    for folder in (mtgjson.daily_dir(), mtgjson.history_dir()):
        for path in sorted(folder.glob("*.json.xz")):
            rep.files += 1
            named, inside = path.name.removesuffix(".json.xz"), _mtgjson_day(path)
            rep.tally(named)
            if inside is None:
                rep.problems.append(f"{_rel(path)}: no readable meta date")
            elif inside.isoformat() != named:
                rep.problems.append(f"{_rel(path)}: its meta says {inside}")
            elif inside > _file_time(path).date():
                rep.problems.append(
                    f"{_rel(path)}: dated after it was fetched, "
                    f"{times.shown(_file_time(path))}"
                )
    _lists(
        rep,
        mtgjson.STORE,
        {file.list: mtgjson.lists_dir(file.list) for file in mtgjson.FILES},
    )
    return rep


def goatbots_days() -> Report:
    """Check each GoatBots day's zip holds that day's price file.

    The file must date from no later than its fetch.
    """
    rep = Report("GoatBots", "day")
    for path in sorted(goatbots.daily_dir().glob("*.zip")):
        rep.files += 1
        named = path.name.removesuffix(".zip")
        rep.tally(named)
        try:
            with zipfile.ZipFile(path) as zf:
                days = goatbots.price_days(zf)
        except goatbots.DAMAGED:
            rep.problems.append(f"{_rel(path)}: not a zip")
        else:
            newest = max(days) if days else None
            if newest is None or newest.isoformat() != named:
                rep.problems.append(f"{_rel(path)}: holds {newest or 'no price file'}")
            # GoatBots' day is Central European, so its date may run a day past the
            # fetch's.
            elif newest > _file_time(path).date() + timedelta(days=1):
                rep.problems.append(
                    f"{_rel(path)}: dated after it was fetched, "
                    f"{times.shown(_file_time(path))}"
                )
    for path in sorted(goatbots.yearly_dir().glob("[0-9][0-9][0-9][0-9].zip")):
        year = int(path.stem)
        try:
            with zipfile.ZipFile(path) as zf:
                last = max(
                    (day for day in goatbots.price_days(zf) if day.year == year),
                    default=None,
                )
        except goatbots.DAMAGED:
            rep.problems.append(f"{_rel(path)}: not a zip")
        else:
            if last != date(year, 12, 31):
                rep.problems.append(
                    f"{_rel(path)}: runs to {last or 'no day of the year'}, short of "
                    "Dec 31"
                )
    _lists(
        rep, goatbots.STORE, {name: goatbots.lists_dir(name) for name in goatbots.LISTS}
    )
    return rep


def _set_times(path: Path) -> list[tuple[int, datetime]]:
    """Return each set in a tcgcsv game's day with its Last-Modified, if it has one.

    The day is kept gzipped, in its runs as kept.json says, or is being fetched.
    """
    if path.name == tcgcsv.KEPT:
        body = tcgcsv.kept_game(path.parent) or b""
    else:
        with gzip.open(path, "rb") if path.suffix == ".gz" else path.open("rb") as f:
            body = f.read()
    return [
        (int(m[1]), datetime.fromisoformat(m[2].decode()))
        for m in TCGCSV_SET.finditer(body)
    ]


def tcgcsv_days() -> Report:
    """Check each tcgcsv day's last-updated.txt says that day, from before its fetch.

    No set under the day may be from a later refresh, and the games not finished are
    noted.
    """
    rep = Report("tcgcsv", "day")
    root = tcgcsv.daily_dir()
    unfinished: list[str] = []
    for folder in sorted(root.iterdir() if root.is_dir() else []):
        if folder.is_dir() and _day(folder.name) is not None:
            _tcgcsv_day(rep, folder, unfinished)
    if unfinished:
        more = (
            f", and {len(unfinished) - SHOWN:,} more" if len(unfinished) > SHOWN else ""
        )
        games = f"{len(unfinished):,} game{'s' * (len(unfinished) != 1)}"
        rep.notes.append(f"{games} unfinished: {', '.join(unfinished[:SHOWN])}{more}")
    _lateness(rep, {"days": tcgcsv.made()}, "list")
    return rep


def _tcgcsv_day(rep: Report, folder: Path, unfinished: list[str]) -> None:
    """Check one tcgcsv day: its last-updated.txt, then each of its games."""
    rep.files += 1
    stamp = folder / "last-updated.txt"
    made: datetime | None = None
    try:
        made = datetime.strptime(stamp.read_text().strip(), "%Y-%m-%dT%H:%M:%S%z")
    except (OSError, ValueError):
        rep.problems.append(f"{_rel(stamp)}: missing or unreadable")
    if made is not None:
        if made.astimezone(UTC).date().isoformat() != folder.name:
            rep.problems.append(f"{_rel(stamp)}: says {made.astimezone(UTC).date()}")
        _made_late(rep, stamp, made, _file_time(stamp))
    for game in sorted(p for p in folder.iterdir() if p.is_dir()):
        _tcgcsv_game(rep, game, made, unfinished)


def _tcgcsv_game(
    rep: Report, game: Path, stamp: datetime | None, unfinished: list[str]
) -> None:
    """Check a tcgcsv game's day.

    Its sets are each from no later refresh than its day's; whether it's finished is
    noted; and its products kept that day are as kept.
    """
    day = date.fromisoformat(game.parent.name)
    record, products = game / tcgcsv.KEPT, game / tcgcsv.PRODUCTS_KEPT
    days = [game / tcgcsv.PRICES, game / tcgcsv.PART]
    if record.exists() and _record_read(rep, record):
        days.append(record)
    if products.exists():
        _record_read(rep, products)
    if stamp is not None:
        for path in days:
            if path.exists():
                _later_sets(rep, path, stamp, day)
    if tcgcsv.finished(game):
        rep.tally(day.isoformat(), "prices")
    if products.exists():
        rep.tally(day.isoformat(), "products")
    why = _unfinished(game)
    if why is not None:
        unfinished.append(f"{day} {game.name} ({why})")


def _record_read(rep: Report, record: Path) -> bool:
    """Check the files a tcgcsv kept record names hash as kept.

    Say whether the record could be read.
    """
    try:
        _hashed(rep, json.loads(record.read_text(encoding="utf-8")))
    except (ValueError, KeyError, TypeError):
        rep.problems.append(f"{_rel(record)}: unreadable")
        return False
    return True


def _later_sets(rep: Report, path: Path, stamp: datetime, day: date) -> None:
    """Note the sets in a tcgcsv game's day from a refresh later than the day's own."""
    try:
        late = [
            (gid, when)
            for gid, when in _set_times(path)
            if when - stamp > tcgcsv.NEXT_REFRESH and when.astimezone(UTC).date() > day
        ]
    except (OSError, EOFError, ValueError, KeyError, TypeError, zstd.ZstdError) as e:
        rep.problems.append(f"{_rel(path)}: unreadable ({e})")
    else:
        if late:
            gid, when = late[0]
            more = f", and {len(late) - 1} more" if len(late) > 1 else ""
            rep.problems.append(
                f"{_rel(path)}: set {gid} is from a later refresh, "
                f"{times.shown(when)}{more}"
            )


def _unfinished(game: Path) -> str | None:
    """Say why a tcgcsv game's day isn't finished, or None if it is."""
    never_fetched = game / tcgcsv.MISSING
    if (game / tcgcsv.PART).exists():
        return "being fetched"
    if never_fetched.exists():
        never = never_fetched.read_text(encoding="utf-8").split()
        return (
            f"{len(never):,} sets never fetched"
            if all(n.isdigit() for n in never)
            else "which unknown"
        )
    if not tcgcsv.finished(game):
        return "no prices kept"
    return None


def scryfall_days() -> Report:
    """Check no day's prices were kept before that day began (UTC).

    Also check whether each bulk type is late.
    """
    rep = Report("Scryfall", "day")
    for path in sorted(scryfall.prices_dir().glob("*.jsonl.gz")):
        rep.files += 1
        day = _day(path.name.removesuffix(".jsonl.gz"))
        got = pricelists.fetched(path)
        if day is not None:
            rep.tally(day.isoformat())
        if day is None:
            rep.problems.append(f"{_rel(path)}: not named by a day")
        elif got is None:
            rep.problems.append(f"{_rel(path)}: no time it was kept")
        elif got.date() < day:
            rep.problems.append(
                f"{_rel(path)}: kept {times.shown(got)}, before its day began"
            )
    published = {
        kind.replace("_", " "): scryfall.publishes(kind) for kind in scryfall.kinds()
    }
    for made in (m for kept in published.values() for m in kept):
        rep.tally(made.astimezone(UTC).date().isoformat())
    _lateness(rep, {kind: made for kind, made in published.items() if made}, "file")
    return rep


# Each source's check, by the name its Report gives it, so one that can't run can be
# named.
CHECKS: dict[str, Callable[[], Report]] = {
    "Card Kingdom": lambda: store(pricelists.CARD_KINGDOM),
    "Mana Pool": lambda: store(pricelists.MANA_POOL),
    "Cardmarket": cardmarket_guides,
    "MTGJSON": mtgjson_files,
    "GoatBots": goatbots_days,
    "tcgcsv": tcgcsv_days,
    "Scryfall": scryfall_days,
}


def run() -> list[Report]:
    """Run every source's check, in the order of CHECKS."""
    return [check() for check in CHECKS.values()]
