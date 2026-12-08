"""Daily TCGplayer prices from tcgcsv.com: each game's prices every day it publishes.

tcgcsv mirrors TCGplayer's catalog and prices once a day and serves them as
plain JSON, no key needed:

    https://tcgcsv.com/last-updated.txt
        when today's data was published
    https://tcgcsv.com/tcgplayer/categories
        every game, with its categoryId
    https://tcgcsv.com/tcgplayer/{categoryId}/groups
        a game's sets ("groups")
    https://tcgcsv.com/tcgplayer/{categoryId}/{groupId}/prices
    https://tcgcsv.com/tcgplayer/{categoryId}/{groupId}/products
        the set's cards: names, numbers, and extendedData (text, rarity, ...)

It used to publish a daily archive of every price file at once. That was taken
down in September 2026 (server costs; the maintainer is waiting on TCGplayer
for terms), with the request that clients fetch the price files one at a time
and never the same file twice in a day. So Riffle keeps its own history: each
day tcgcsv publishes, for everything it carries but comics, it fetches every
group's ("set's") price file and keeps the responses as returned:

    <data_dir>/tcgcsv/daily/<day>/last-updated.txt
        tcgcsv's stamp for the day
    <data_dir>/tcgcsv/daily/<day>/categories.json
        the category list that day
    <data_dir>/tcgcsv/daily/<day>/<game>/groups.json
        the groups response
    <data_dir>/tcgcsv/daily/<day>/<game>/prices.jsonl.part
        while the game is being fetched
    <data_dir>/tcgcsv/daily/<day>/<game>/kept.json
        the game, finished: its list's entry, as a watch log's
    <data_dir>/tcgcsv/daily/<day>/<game>/missing.txt
        the sets never fetched, if any
    <data_dir>/tcgcsv/lists/<game>/<base's stamp>/...
        each finished day's list (riffle.runs)

A game's list is one line per set, sorted by set:

    {"groupId": ..., "fetched": <UTC>, "lastModified": <UTC>,
     "response": <the price file>}

kept by the run rule under the day's stamp: the run's first whole, twice, and
each later day as a difference against it. Until 2026-09-29 a finished game was
<day>/<game>/prices.jsonl.gz; those stay.

<day> is the date from last-updated.txt. `riffle watch tcgcsv` asks for it when
riffle.watch.cadence says, learned from tcgcsv's own stamps and checks, and fetches a
new day when it comes: each set is appended to the game's part file as it arrives, and a
set that fails is asked for by the next run, which asks for nothing already kept. A game
with every set is kept; one a day left unfinished is kept as it stood at the next day's
run, with missing.txt. Every check and every day fetched goes in
<data_dir>/tcgcsv/watch/<month>.jsonl. Each set goes under the day its own Last-Modified
says: one from the next refresh moves the run on to that day. Days kept before resuming
came in have no times on their lines. The games in GAMES are named by their tcgcsv
category and resolved to IDs at run time; every other category is kept too, named by its
slug (pokemon-japan), except the comics SKIPPED lists. Nothing here reads the files
back: the price loader (v0.4.0) does. Headers, retries, and 429 handling: riffle.net.

Each set's products are the catalog that names a price's productId, for every game
tcgcsv carries, and they're asked after the day's prices, by the same runs:

    <data_dir>/tcgcsv/daily/<day>/<game>/products.jsonl.part
        the sets asked that day
    <data_dir>/tcgcsv/daily/<day>/<game>/products.json
        the game's products, kept: its list's entry, as kept.json
    <data_dir>/tcgcsv/products/<game>/<base's stamp>/...
        each day's whole list (riffle.runs)

A set's products are asked when the set is new, when its modifiedOn on the day's set
list isn't the one they were asked under, or when they weren't asked since the day
before's publish: every set every two days. tcgcsv writes a set's products file only
when it changes, and the set's modifiedOn is its newest product's (checked 2026-10-03),
so the third is the net under the second: each run counts the sets it caught. New sets
go first, then changed ones, then the longest unasked, across every game. A game's list
is one line per set on the day's set list, sorted by set, each the latest asked:

    {"groupId": ..., "fetched": <UTC>, "lastModified": <UTC>, "modifiedOn": ...,
     "response": ...}

kept under the day's stamp once none of its sets is due; one a day left unfinished is
kept as it stood at the next day's run. A set gone from the set list is in the lists
before.

Every request sent is counted under its UTC day in <data_dir>/tcgcsv/requests.json, by
every run, each retry included (riffle.net.counting), and no day asks for more than
DAILY_REQUESTS. The file keeps the last fourteen days (riffle.sources.pace.Budget); one
that can't be read is set aside and the count starts fresh
(riffle.trickle.set_aside_damaged). Prices come first: products ask only what the day
leaves, and while the day's prices are still to come, they leave room for them.

A price or products file served on more than one line can't be a line of a list as it
is, so its line holds it as a JSON string of the text served: kept as served, and told
apart from a file kept as it is by being a string. Whitespace around a file is not kept.

A throttle that outlasts riffle.net's tries (net.Throttled) ends the run's asking, as no
answer does: riffle.net keeps the time tcgcsv asked to be left alone until, and nothing
more is asked.
"""

import gzip
import hashlib
import json
import re
import time
from collections.abc import Callable
from dataclasses import dataclass, field
from datetime import UTC, date, datetime, timedelta
from pathlib import Path
from typing import Any

from riffle import files, net, runs, times, trickle
from riffle.common import files as common_files
from riffle.common.errors import Unreadable
from riffle.common.times import http_date
from riffle.common.words import count
from riffle.config import data_dir
from riffle.progress import SILENT, Step, Tracker
from riffle.runs import zstd
from riffle.sources.pace import Budget
from riffle.watch import cadence, lateness, watching

BASE = "https://tcgcsv.com"
STORE = "tcgcsv"
# Game code -> the game's category name on tcgcsv; IDs are looked up at run time. These
# are the games played; every other category is kept too, named by its slug. Each game
# is its own step.
GAMES = {"mtg": "Magic", "fab": "Flesh & Blood TCG", "op": "One Piece Card Game"}
# The only categories not kept, by ID: Marvel and DC comics alone are 19,800 groups,
# twice tcgcsv's daily request limit. Card games, miniatures, board games, and supplies
# all are.
SKIPPED = {69: "Marvel Comics", 70: "DC Comics"}
# tcgcsv asks for under 10,000 a day; games past this wait for the next day.
DAILY_REQUESTS = 9_000
OVER_BUDGET = "past the day's request budget; the next day's run gets it"
NO_ANSWER = "not asked: tcgcsv gave no answer"
PAUSED = "not asked: tcgcsv asked for a pause"
# A file this far past its day's stamp came from the next refresh.
NEXT_REFRESH = timedelta(hours=1)
# PRICES: before 2026-09-29.
PRICES, PART, MISSING = "prices.jsonl.gz", "prices.jsonl.part", "missing.txt"
KEPT = "kept.json"
# The watch log's kinds of entry.
CHECKED, DAY, PRODUCTS = "last-updated", "day", "products"
PRODUCTS_PART, PRODUCTS_KEPT = "products.jsonl.part", "products.json"
# Each UTC day's requests: products, and the rest.
REQUESTS, OTHER = "requests.json", "other"
# A set's products not asked for AGE before its day's publish are asked again: at first
# every set every two days, decided 2026-09-29 to keep a day near 7,300 requests (every
# day would take about 9,600, past what tcgcsv's maintainer has OK'd). The age is
# learned from the log (_age): QUIET of sweeps that asked sets again and found none
# changed doubles it, up to AGE_MOST, and a sweep that finds one brings it back to AGE.
AGE = timedelta(days=1)
AGE_MOST = timedelta(days=8)
QUIET = timedelta(days=30)
# Last-updated.txt: 2026-09-24T20:05:50+0000.
STAMP = "%Y-%m-%dT%H:%M:%S%z"
SET_LINE = re.compile(rb'^\{"groupId": (\d+),', re.MULTILINE)
PRODUCT_LINE = re.compile(
    rb'^\{"groupId": (\d+), "fetched": "([^"]*)", "lastModified": (?:null|"[^"]*"), '
    rb'"modifiedOn": (null|"(?:[^"\\]|\\.)*"), "response": '
)

# url -> body and headers, or None for 404
Fetch = Callable[[str], net.Reply | None]
# What ends a run's asking of tcgcsv: no answer, or a pause it asked for.
HALTS = (net.NoAnswer, net.Throttled)


def _halted(e: net.FetchError) -> tuple[str, str]:
    """Say what ended the asking, and what each game or step not asked after it says."""
    if isinstance(e, net.Throttled):
        return f"tcgcsv asked for a pause ({e})", PAUSED
    return f"tcgcsv gave no answer ({e})", NO_ANSWER


@dataclass
class Snapshot:
    """What a run kept of tcgcsv's day, and what it couldn't."""

    day: date
    """tcgcsv's day when the run began."""
    fetched: list[str] = field(default_factory=list)
    """Games finished this run."""
    skipped: list[str] = field(default_factory=list)
    """Games already finished for the day."""
    failed: list[tuple[str, str]] = field(default_factory=list)
    """Each game that failed, and why."""
    empty: list[str] = field(default_factory=list)
    """Games tcgcsv lists but has no set list for."""
    groups: dict[str, int] = field(default_factory=dict)
    """Each game finished, and the sets in its finished file."""
    requests: int = 0
    """Every request this run but the products'."""
    refreshed: date | None = None
    """A day tcgcsv published mid-run, which the rest of the run went under."""
    products: "Products | None" = None
    """The products step, when it ran."""


@dataclass
class Products:
    """A run's products step: the sets asked, by why each was due."""

    made: str
    """The stamp of the day they went under."""
    due: int = 0
    """Sets due, not asked yet that day."""
    asked: int = 0
    """Requests."""
    new: int = 0
    """Kept: never asked before."""
    modified: int = 0
    """Kept: with a modifiedOn they weren't asked under."""
    aged: int = 0
    """Kept: not asked since the day before's publish."""
    changed: int = 0
    """Of the aged, those whose products had changed all the same."""
    owed: int = 0
    """Due, past what the day's requests leave."""
    failed: list[tuple[str, int, str]] = field(default_factory=list)
    """Each set that failed, by game, and why: asked the next day."""
    silent: str = ""
    """Why tcgcsv gave no answer, or asked for a pause, which stopped the step."""
    throttled: bool = False
    """It was a pause tcgcsv asked for."""
    age: timedelta = AGE
    """How long a set's products went unasked before they were due again (_age)"""
    kept: list[str] = field(default_factory=list)
    """Games whose day's list was kept."""
    unkept: list[tuple[str, str]] = field(default_factory=list)
    """Each game whose list couldn't be kept, and why."""


@dataclass
class Watched:
    """What a watch did: whether it asked, and the day it fetched."""

    busy: bool = False
    """Another run held tcgcsv: nothing asked."""
    asked: bool = False
    """Last-updated.txt was asked for."""
    snap: Snapshot | None = None
    """The day fetched, when one was."""
    plan: cadence.Plan | None = None
    """When it's asked next, when it wasn't due."""


@dataclass
class _Run:
    """One run's settings and the day it keeps under."""

    fetch: Fetch
    delay: float
    tracker: Tracker
    snap: Snapshot
    day: date
    """The day sets go under."""
    stamp: datetime
    """The stamp tcgcsv gave that day."""
    clock: Callable[[], datetime]
    silent: str = ""
    """What each game not asked says, once tcgcsv gave no answer or asked to pause."""

    def spent(self) -> int:
        """Requests asked of tcgcsv today (UTC), by every run."""
        return sum(requests_on(self.clock().astimezone(UTC).date()).values())


@dataclass
class _Tally:
    """One game's sets for one day."""

    listed: int
    """On the day's set list."""
    had: int
    """Of those, kept before this run."""
    kept: int = 0
    """Kept this run."""
    failed: list[tuple[int, str]] = field(default_factory=list)
    """Each set that failed, and why: asked again next run."""
    halt: net.FetchError | None = None
    """No answer, or a pause, which stopped the game."""
    unstamped: int = 0
    """Kept with no Last-Modified, so under the run's day."""


def _get(url: str) -> net.Reply | None:
    return net.get_reply(url, accept="application/json")


def daily_dir() -> Path:
    """Return the folder each day's price files are kept under."""
    return data_dir() / "tcgcsv" / "daily"


def day_dir(day: date, game: str) -> Path:
    """Return the folder a game's price files for a day are kept in."""
    return daily_dir() / day.isoformat() / game


def lists_dir(game: str) -> Path:
    """Return the runs folder a game's finished price days are kept in."""
    return data_dir() / STORE / "lists" / game


def products_dir(game: str) -> Path:
    """Return the runs folder a game's products are kept in."""
    return data_dir() / STORE / PRODUCTS / game


def requests_on(day: date) -> dict[str, int]:
    """Return every run's tcgcsv requests on a UTC day, by kind: products, and other."""
    return dict(_budget().days.get(day, {}))


def _requests_path() -> Path:
    return data_dir() / STORE / REQUESTS


def _days(found: object) -> dict[date, dict[str, int]]:
    """Return the days requests.json holds.

    Raises:
        Unreadable: It holds something else.
    """
    if not isinstance(found, dict):
        raise Unreadable(_requests_path(), "is not a JSON object")
    try:
        days = {date.fromisoformat(day): kinds for day, kinds in found.items()}
    except (TypeError, ValueError) as e:
        raise Unreadable(
            _requests_path(), f"holds a day that is not a date ({e})"
        ) from e
    if not all(
        isinstance(kinds, dict)
        and all(isinstance(n, int) and not isinstance(n, bool) for n in kinds.values())
        for kinds in days.values()
    ):
        raise Unreadable(
            _requests_path(), "holds a day whose counts are not whole numbers"
        )
    return days


def _budget() -> Budget:
    """Read requests.json: each UTC day's requests by kind; a fresh count if damaged."""
    path = _requests_path()
    try:
        return Budget(_days(common_files.read_json(path, {})))
    except Unreadable as e:
        trickle.set_aside_damaged(path, e.why)
        return Budget()


def _record_requests(kind: str, sent: list[datetime]) -> None:
    """Count requests sent at these times under their UTC days.

    The file is written as it always was.
    """
    budget = _budget()
    for at in sent:
        budget.count(at, kind)
    days = ",\n".join(
        f"{json.dumps(d.isoformat())}: {json.dumps(budget.days[d], sort_keys=True)}"
        for d in sorted(budget.days)
    )
    _write(_requests_path(), f"{{\n{days}\n}}\n".encode())


def _counted(fetch: Fetch, clock: Callable[[], datetime]) -> Fetch:
    """Wrap fetch so each request it sends counts under its UTC day in requests.json.

    Every request riffle.net sends is counted, each retry and each failed connection
    included, so every run of the day sees them. A fetch that sends nothing riffle.net
    can count, such as one refused before it goes, counts as one, so the day is never
    undercounted.
    """

    def ask(url: str) -> net.Reply | None:
        kind = PRODUCTS if url.endswith("/products") else OTHER
        with net.counting() as sent:
            try:
                return fetch(url)
            finally:
                _record_requests(kind, [each.at for each in sent] or [clock()])

    return ask


def finished(game_dir: Path) -> bool:
    """Whether a game's day is finished: in its runs, or gzipped before 2026-09-29."""
    return (game_dir / KEPT).exists() or (game_dir / PRICES).exists()


def kept_game(game_dir: Path) -> bytes | None:
    """A finished game's day as kept, one line per set; None if it isn't finished."""
    record = game_dir / KEPT
    if record.exists():
        return runs.rebuild(
            data_dir() / json.loads(record.read_text(encoding="utf-8"))["file"]
        )
    old = game_dir / PRICES
    return gzip.decompress(old.read_bytes()) if old.exists() else None


def _published(text: str) -> datetime:
    """Read last-updated.txt's stamp, which names its zone (STAMP).

    Raises:
        ValueError: It is not such a stamp.
    """
    return datetime.strptime(text.strip(), STAMP)  # noqa: DTZ007


def _published_in(path: Path) -> datetime | None:
    """Read a kept last-updated.txt; None when it can't be read."""
    try:
        return _published(path.read_text())
    except (OSError, ValueError):
        return None


def made() -> list[datetime]:
    """Return each kept day's publish time from its last-updated.txt, oldest first."""
    paths = daily_dir().glob("*/last-updated.txt") if daily_dir().is_dir() else []
    return sorted(
        at.astimezone(UTC) for path in paths if (at := _published_in(path)) is not None
    )


def _date(name: str) -> date | None:
    try:
        return date.fromisoformat(name)
    except ValueError:
        return None


def last_updated(
    fetch: Fetch = _get, clock: Callable[[], datetime] | None = None
) -> datetime:
    """Return when tcgcsv last refreshed its data, as 2026-09-24T20:05:50+0000 says it.

    Raises:
        riffle.net.FetchError: It wasn't served, or was served as something else (set
            aside).
    """
    reply = fetch(f"{BASE}/last-updated.txt")
    if reply is None:
        raise net.FetchError("HTTP 404")
    text = reply.body.decode(errors="replace").strip()
    try:
        return _published(text)
    except ValueError as e:
        now = (clock or times.now)()
        raise _broken(
            "last-updated.txt",
            reply,
            f"unexpected last-updated.txt: {text[:40]!r}",
            now,
        ) from e


def _broken(served: str, reply: net.Reply, why: str, now: datetime) -> watching.Broken:
    """Set aside a file served whole that isn't what it should be, once a publish.

    It is logged under served (riffle.watch.watching.broken_logged) and named by its
    Last-Modified, else its ETag.
    """
    modified = http_date(reply.headers.get("last-modified"))
    publish = runs.name(modified) if modified else reply.headers.get("etag")
    # mtg/23.json is set aside as mtg-23-<UTC time>.json.
    named = served.replace("/", "-")
    fresh = data_dir() / STORE / f"{named}.new"
    fresh.parent.mkdir(parents=True, exist_ok=True)
    fresh.write_bytes(reply.body)
    try:
        return watching.broken_logged(STORE, served, publish, fresh, named, now, why)
    finally:
        fresh.unlink(missing_ok=True)


def _parse(body: bytes, what: str) -> dict[str, Any]:
    """Return the response as a dict with a "results" list.

    Raises:
        riffle.net.FetchError: It is something else, named by what.
    """
    try:
        doc = json.loads(body)
        if not isinstance(doc, dict) or not isinstance(doc["results"], list):
            raise KeyError("results")
    except (ValueError, KeyError, TypeError) as e:
        raise net.FetchError(
            f"{what}: not the expected JSON" if what else "not the expected JSON"
        ) from e
    return doc


def _results(body: bytes, what: str) -> list[dict[str, Any]]:
    results: list[dict[str, Any]] = _parse(body, what)["results"]
    return results


def _set_ids(body: bytes) -> list[int]:
    """A groups response's set IDs, sorted."""
    try:
        return sorted(int(g["groupId"]) for g in _results(body, "groups"))
    except (KeyError, TypeError, ValueError) as e:
        raise net.FetchError("groups: a group without a whole-number groupId") from e


def _one_line(body: bytes) -> str:
    """Return a file as its set's line holds it.

    A one-line file is kept verbatim; any other is kept as the text served, as a JSON
    string.

    Raises:
        riffle.net.FetchError: The file is not the JSON expected, or not UTF-8.
    """
    # json.loads also reads UTF-16 and UTF-32; the file is UTF-8.
    _parse(body, "")
    try:
        text = body.decode("utf-8")
    except UnicodeDecodeError as e:
        raise net.FetchError("not UTF-8") from e
    one = text.strip()
    return (
        one
        if "\n" not in one and "\r" not in one
        else json.dumps(text, ensure_ascii=False)
    )


def _utc(t: datetime) -> str:
    return t.astimezone(UTC).isoformat(timespec="seconds")


def resolve(
    cats: list[dict[str, Any]], games: dict[str, str] = GAMES
) -> dict[str, int]:
    """Game code -> tcgcsv categoryId, matched by name (case-insensitive).

    Unknown games are left out.
    """
    by_name = {
        str(c.get("name", "")).casefold(): int(c["categoryId"])
        for c in cats
        if "categoryId" in c
    }
    return {
        code: by_name[name.casefold()]
        for code, name in games.items()
        if name.casefold() in by_name
    }


def kept(cats: list[dict[str, Any]]) -> dict[str, int]:
    """Return game code -> categoryId for every category in tcgcsv's list but SKIPPED.

    Each code is the category's name as a slug. Two names can make one slug: the
    category listed last keeps it, as it did before codes were told apart, and each
    other is named by its slug and its ID (dragon-ball-super-fusion-world-81), as
    Cardmarket's games are.
    """
    codes: dict[str, int] = {}
    for c in reversed(cats):
        if "categoryId" in c and int(c["categoryId"]) not in SKIPPED:
            cid = int(c["categoryId"])
            name = watching.slug(str(c.get("name", ""))) or str(cid)
            codes[f"{name}-{cid}" if name in codes else name] = cid
    return codes


def _write(dest: Path, body: bytes) -> None:
    with files.replacing(dest) as part:
        part.write_bytes(body)


def _keep_stamp(stamp: datetime) -> None:
    """A day's last-updated.txt, kept the first time."""
    path = daily_dir() / stamp.date().isoformat() / "last-updated.txt"
    if not path.exists():
        _write(path, stamp.strftime(STAMP).encode())


def _categories(
    snap: Snapshot, fetch: Fetch, clock: Callable[[], datetime]
) -> list[dict[str, Any]]:
    """The day's category list, fetched once a day and kept beside its price files."""
    path = daily_dir() / snap.day.isoformat() / "categories.json"
    if path.exists():
        return _results(path.read_bytes(), "categories")
    reply = fetch(f"{BASE}/tcgplayer/categories")
    snap.requests += 1
    if reply is None:
        raise net.FetchError("categories: HTTP 404")
    try:
        cats = _results(reply.body, "categories")
    except net.FetchError as e:
        raise _broken("categories.json", reply, str(e), clock()) from e
    _write(path, reply.body)
    return cats


def _groups(category: int, game_dir: Path, run: _Run) -> list[int] | None:
    """Return a game's set IDs for the day, sorted, from its groups.json.

    The file is fetched and kept the first time, and read back after.

    Returns:
        The set IDs, or None when tcgcsv has no set list for the category (404).
    """
    path = game_dir / "groups.json"
    if path.exists():
        return _set_ids(path.read_bytes())
    time.sleep(run.delay)
    run.snap.requests += 1
    reply = run.fetch(f"{BASE}/tcgplayer/{category}/groups")
    if reply is None:
        return None
    try:
        group_ids = _set_ids(reply.body)
    except net.FetchError as e:
        raise _broken(f"{game_dir.name}/groups.json", reply, str(e), run.clock()) from e
    _write(path, reply.body)
    return group_ids


def _kept_sets(part: Path) -> set[int]:
    """Return the sets a part file holds.

    A last line cut off mid-write is dropped first, so the next set appended starts a
    line of its own.
    """
    try:
        text = part.read_bytes()
    except FileNotFoundError:
        return set()
    whole = text[: text.rfind(b"\n") + 1]
    if len(whole) < len(text):
        with part.open("r+b") as f:
            f.truncate(len(whole))
    return {int(found.group(1)) for found in SET_LINE.finditer(whole)}


def _append(
    part: Path,
    gid: int,
    fetched: datetime,
    modified: datetime | None,
    response: str,
    on: str | None = None,
) -> None:
    """Append a set's line: its ID, when fetched and last modified (UTC), then the file.

    A products line also holds the modifiedOn the set was asked under, as JSON (on).
    """
    at, mod = json.dumps(_utc(fetched)), json.dumps(modified and _utc(modified))
    more = "" if on is None else f'"modifiedOn": {on}, '
    part.parent.mkdir(parents=True, exist_ok=True)
    with part.open("a", encoding="utf-8") as f:
        f.write(
            f'{{"groupId": {gid}, "fetched": {at}, "lastModified": {mod}, '
            f'{more}"response": {response}}}\n'
        )


def _finish(game_dir: Path, stamp: datetime) -> tuple[list[int] | None, runs.Kept]:
    """Keep a game's part file in its runs under the day's stamp, a sorted line per set.

    missing.txt names the day's sets not in it, and kept.json says where it is kept.

    Returns:
        The sets missing, or None when the day's set list wasn't kept to tell; and how
        the file was kept.
    """
    part = game_dir / PART
    # No part: a set list with no sets.
    text = part.read_bytes() if part.exists() else b""
    lines: dict[int, bytes] = {}
    for line in text[: text.rfind(b"\n") + 1].splitlines():
        found = SET_LINE.match(line)
        if found:
            lines.setdefault(int(found.group(1)), line)
    try:
        missing: list[int] | None = [
            g
            for g in _set_ids((game_dir / "groups.json").read_bytes())
            if g not in lines
        ]
    except (OSError, net.FetchError):
        missing = None
    if missing is None:
        _write(game_dir / MISSING, b"unknown: the day's set list wasn't kept\n")
    elif missing:
        _write(game_dir / MISSING, "".join(f"{g}\n" for g in missing).encode())
    data = b"".join(lines[gid] + b"\n" for gid in sorted(lines))
    kept = runs.keep(lists_dir(game_dir.name), stamp, data)
    record = watching.record(kept) | {"day": game_dir.parent.name, "sets": len(lines)}
    _write(game_dir / KEPT, json.dumps(record).encode())
    part.unlink(missing_ok=True)
    return missing, kept


def _day_stamp(folder: Path, day: date) -> datetime:
    """A day's stamp from its last-updated.txt; midnight UTC when there is none."""
    found = _published_in(folder / "last-updated.txt")
    return (
        found if found is not None else datetime.combine(day, datetime.min.time(), UTC)
    )


def _finish_days(run: _Run) -> None:
    """Finish every game a day before the run's left part-way, as it stood.

    tcgcsv has moved on, so the sets it lacks can't be fetched now. A day with a game
    short warns.
    """
    root = daily_dir()
    for folder in sorted(root.iterdir()) if root.is_dir() else []:
        day = _date(folder.name)
        games = sorted(
            p.parent for p in folder.glob(f"*/{PART}") if not finished(p.parent)
        )
        if day is not None and day < run.day and games:
            _finish_day(run.tracker.step(f"tcgcsv {day}"), folder, day, games)


def _finish_day(step: Step, folder: Path, day: date, games: list[Path]) -> None:
    """Finish an earlier day's games as they stood, as a step of its own."""
    short = []
    try:
        for game_dir in games:
            missing, _ = _finish(game_dir, _day_stamp(folder, day))
            if missing is None:
                short.append(f"{game_dir.name}, which unknown")
            elif missing:
                short.append(f"{game_dir.name} {len(missing):,}")
    except OSError as e:
        step.fail(str(e))
        return
    if short:
        step.warn(
            "finished as it stood; sets never fetched, named in missing.txt: "
            f"{', '.join(short)}"
        )
    else:
        step.ok(f"finished {count(len(games), 'game')}")


def _refresh(run: _Run, modified: datetime) -> None:
    """Move the run on to the day tcgcsv published mid-run, which modified falls on.

    last-updated.txt is read again for that day's stamp. tcgcsv writes it last, so until
    it says the new day, the set's own time stands in.
    """
    run.day, run.stamp = modified.date(), modified
    run.snap.refreshed = run.day
    time.sleep(run.delay)
    run.snap.requests += 1
    try:
        stamp: datetime | None = last_updated(run.fetch, run.clock)
    except net.FetchError:
        stamp = None
    if stamp is not None and stamp.date() == run.day:
        run.stamp = stamp
        _keep_stamp(stamp)


def _sets(
    game: str, category: int, group_ids: list[int], run: _Run, step: Step
) -> _Tally:
    """Ask for the day's sets not yet kept, appending each to the part file as it comes.

    A set that fails isn't written; one served broken is set aside once a publish
    (_broken). No answer, or a pause tcgcsv asks for, stops the game. A set from the
    next refresh goes under its own day and ends this one: the run moves on to that day.
    """
    day = run.day
    have = _kept_sets(day_dir(day, game) / PART)
    todo = [g for g in group_ids if g not in have]
    if run.spent() + len(todo) > DAILY_REQUESTS:
        raise net.FetchError(OVER_BUDGET)
    tally = _Tally(len(group_ids), len(group_ids) - len(todo))
    step.update(tally.had, tally.listed)
    for gid in todo:
        moved = _set(game, category, gid, day, run, tally)
        if moved or tally.halt is not None:
            break
        step.update(tally.had + tally.kept)
    return tally


def _set(
    game: str, category: int, gid: int, day: date, run: _Run, tally: _Tally
) -> bool:
    """Ask for a set's prices and append them to its game's part file, counted in tally.

    Returns:
        Whether the set came from the next refresh, which moved the run on to its day.
    """
    time.sleep(run.delay)
    run.snap.requests += 1
    fetched = run.clock()
    reply: net.Reply | None = None
    try:
        reply = run.fetch(f"{BASE}/tcgplayer/{category}/{gid}/prices")
        # null: no price file (404).
        response = "null" if reply is None else _one_line(reply.body)
    except HALTS as e:
        tally.halt = e
        return False
    except net.FetchError as e:
        # A reply that isn't a price file is set aside; the game's line says it's asked
        # again.
        aside = (
            e
            if reply is None
            else _broken(f"{game}/{gid}.json", reply, str(e), run.clock())
        )
        tally.failed.append((gid, str(aside).removesuffix(", asked again next run")))
        return False
    except OSError as e:
        tally.failed.append((gid, str(e)))
        return False
    modified = None if reply is None else http_date(reply.headers.get("last-modified"))
    tally.unstamped += reply is not None and modified is None
    moved = (
        modified is not None
        and modified - run.stamp > NEXT_REFRESH
        and modified.date() > day
    )
    if moved and modified is not None:
        _refresh(run, modified)
    try:
        _append(day_dir(run.day, game) / PART, gid, fetched, modified, response)
    except OSError as e:
        tally.failed.append((gid, str(e)))
        return False
    tally.kept += not moved
    return moved


def _game(game: str, category: int | None, name: str, run: _Run) -> None:
    """Ask for a game as its own step: its set list, then the price files not yet kept.

    category is None when no category goes by the game's name. A category tcgcsv lists
    but has no set list for is skipped, noted on its step, unless it is one of GAMES:
    then it fails. Whatever goes wrong fails only this game, which keeps what it has.
    """
    step = run.tracker.step(f"tcgcsv {game}", unit="sets")
    notes: list[str] = []
    try:
        if run.silent:
            raise net.FetchError(run.silent)
        if category is None:
            raise net.FetchError(f"tcgcsv has no category named {name!r}")
        while True:
            if run.spent() >= DAILY_REQUESTS:
                raise net.FetchError(OVER_BUDGET)
            day = run.day
            group_ids = _groups(category, day_dir(day, game), run)
            if group_ids is None:
                if game in GAMES:
                    raise net.FetchError("groups: HTTP 404")
                run.snap.empty.append(game)
                step.ok("no sets on tcgcsv (HTTP 404); skipped")
                return
            tally = _sets(game, category, group_ids, run, step)
            if run.day == day:
                break
            notes.append(
                f"{tally.had + tally.kept:,} of {tally.listed:,} sets kept for {day}; "
                f"tcgcsv published {run.day} mid-run, and the rest go under it"
            )
        _outcome(game, tally, notes, run, step)
    except (net.FetchError, OSError) as e:
        if isinstance(e, HALTS):
            run.silent = _halted(e)[1]
        why = "; ".join([*notes, str(e)])
        run.snap.failed.append((game, why))
        step.fail(why)


def _outcome(game: str, tally: _Tally, notes: list[str], run: _Run, step: Step) -> None:
    """End a game's step: finished with every set, else failed, saying what it lacks."""
    have = tally.had + tally.kept
    flags = (
        [f"{tally.unstamped:,} without a Last-Modified, kept under {run.day}"]
        if tally.unstamped
        else []
    )
    if have == tally.listed:
        _, kept = _finish(day_dir(run.day, game), run.stamp)
        run.snap.groups[game] = tally.listed
        run.snap.fetched.append(game)
        sets = count(have, "set")
        if tally.had:
            sets = f"the last {count(tally.kept, 'set')} of {tally.listed:,}"
        sets += f", kept as {watching.how(kept)}"
        (step.warn if notes or flags else step.ok)("; ".join([*notes, sets, *flags]))
        return
    lacks = f"{have:,} of {tally.listed:,} sets kept"
    if tally.halt is not None:
        why, run.silent = _halted(tally.halt)
        lacks += f"; {why}, the rest asked again next run"
    # Short without a failure is only ever no answer.
    else:
        gid, why = tally.failed[0]
        more = (
            f", and {count(len(tally.failed) - 1, 'more set')}"
            if len(tally.failed) > 1
            else ""
        )
        lacks += f"; set {gid} failed ({why}){more}, asked again next run"
    why = "; ".join([*notes, lacks, *flags])
    run.snap.failed.append((game, why))
    step.fail(why)


@dataclass(frozen=True)
class _Line:
    """A set's line in a game's kept products.

    It holds when the set was asked, the modifiedOn it was asked under (as JSON), and
    its response's SHA-256.
    """

    fetched: datetime
    on: str
    sha256: str


@dataclass(frozen=True)
class _Due:
    """A set whose products are due."""

    game: str
    category: int
    gid: int
    why: str
    """"new", "modified" or "aged"."""
    on: str
    """Its modifiedOn on the day's set list, as JSON."""
    last: _Line | None
    """Its line in the game's latest list, if it has one."""


def _lines(data: bytes) -> dict[int, bytes]:
    """A products list's or part file's whole lines, by set; a set's last stands."""
    found = {}
    for line in data[: data.rfind(b"\n") + 1].splitlines():
        match = SET_LINE.match(line)
        if match:
            found[int(match.group(1))] = line
    return found


def _asked(line: bytes) -> _Line | None:
    """A products line's _Line; None for one this module didn't write."""
    found = PRODUCT_LINE.match(line)
    if found is None:
        return None
    try:
        fetched = datetime.fromisoformat(found.group(2).decode())
    except ValueError:
        return None
    return _Line(
        fetched,
        found.group(3).decode(),
        hashlib.sha256(line[found.end() : -1]).hexdigest(),
    )


def _latest_products(game: str) -> bytes:
    """A game's latest products list as kept; nothing before its first."""
    found = runs.kept(products_dir(game))
    return runs.rebuild(found[next(reversed(found))]) if found else b""


def _set_list(path: Path) -> dict[int, str]:
    """A game's set list for a day (its groups.json): each set's modifiedOn, as JSON."""
    try:
        return {
            int(g["groupId"]): json.dumps(
                g.get("modifiedOn") if isinstance(g.get("modifiedOn"), str) else None
            )
            for g in _results(path.read_bytes(), "groups")
        }
    except (KeyError, TypeError, ValueError, AttributeError) as e:
        raise net.FetchError("groups: a group without a whole-number groupId") from e


def _finish_products(game_dir: Path, stamp: datetime) -> tuple[runs.Kept, int]:
    """Keep a game's products for a day in its runs under the day's stamp.

    The latest list's lines with the day's over them, one for each set on the day's set
    list, sorted by set; and products.json saying where.

    Returns:
        How the list was kept, and how many sets on the day's set list are in no line
        yet.
    """
    part = game_dir / PRODUCTS_PART
    fresh = _lines(part.read_bytes())
    lines = _lines(_latest_products(game_dir.name)) | fresh
    try:
        listed = list(_set_list(game_dir / "groups.json"))
    except (OSError, net.FetchError):
        # The day's set list wasn't kept: every set there's a line for.
        listed = list(lines)
    whole = {gid: lines[gid] for gid in listed if gid in lines}
    kept = runs.keep(
        products_dir(game_dir.name),
        stamp,
        b"".join(whole[g] + b"\n" for g in sorted(whole)),
    )
    missing = len(listed) - len(whole)
    record = watching.record(kept) | {
        "day": game_dir.parent.name,
        "sets": len(whole),
        "asked": len(fresh),
        "missing": missing,
    }
    _write(game_dir / PRODUCTS_KEPT, json.dumps(record).encode())
    part.unlink()
    return kept, missing


def _finish_product_days(run: _Run) -> None:
    """Keep every game's products an earlier day left part-way, as they stood.

    tcgcsv has moved on, and the sets still due are asked under the run's day.
    """
    root = daily_dir()
    for folder in sorted(root.iterdir()) if root.is_dir() else []:
        day = _date(folder.name)
        parts = sorted(folder.glob(f"*/{PRODUCTS_PART}"))
        if day is not None and day < run.day and parts:
            _finish_product_day(
                run.tracker.step(f"tcgcsv {day} products"), folder, day, parts, run.day
            )


def _finish_product_day(
    step: Step, folder: Path, day: date, parts: list[Path], under: date
) -> None:
    """Keep one earlier day's products as they stood, as a step of its own."""
    done, short, failed = 0, [], []
    for part in parts:
        if (part.parent / PRODUCTS_KEPT).exists():
            # Kept already, by a run cut off before it could remove this.
            part.unlink()
        else:
            try:
                _, missing = _finish_products(part.parent, _day_stamp(folder, day))
            except (OSError, zstd.ZstdError) as e:
                failed.append(f"{part.parent.name} ({e})")
                missing = None
            done += missing is not None
            if missing:
                short.append(f"{part.parent.name} {missing:,}")
    said = f"kept {count(done, 'game')} as they stood"
    if short:
        said += f"; sets never asked, asked under {under}: {', '.join(short)}"
    if failed:
        step.fail(f"{said}; not kept, the part file left: {', '.join(failed)}")
    else:
        (step.warn if short else step.ok)(said)


def _product_games(games: dict[str, str] | None, run: _Run) -> list[tuple[str, int]]:
    """Return the games whose products the run asks, in the prices' order.

    Each has a set list for the run's day, and its products for the day not yet kept.
    """
    try:
        cats = _results(
            (daily_dir() / run.day.isoformat() / "categories.json").read_bytes(),
            "categories",
        )
        named = GAMES if games is None else games
        ids = resolve(cats, named)
        order = [(game, ids[game]) for game in named if game in ids]
        if games is None:
            order += [
                (game, cid)
                for game, cid in sorted(kept(cats).items())
                if cid not in ids.values()
            ]
    except (OSError, net.FetchError, KeyError, TypeError, ValueError):
        return []
    return [
        (game, cid)
        for game, cid in order
        if (day_dir(run.day, game) / "groups.json").exists()
        and not (day_dir(run.day, game) / PRODUCTS_KEPT).exists()
    ]


def _why_due(line: _Line | None, on: str, before: datetime) -> str | None:
    """Say why a set's products are due: new, modified, or aged; else None."""
    if line is None:
        return "new"
    if line.on != on:
        return "modified"
    return "aged" if line.fetched < before else None


def _queue(order: list[tuple[str, int]], run: _Run, res: Products) -> list[_Due]:
    """Return every set due, in the order asked.

    New sets come first, then modified, then the longest unasked (res.age or more before
    the day's stamp), each first by game order. A game whose set list or products can't
    be read is left out.
    """
    queues: dict[str, list[_Due]] = {"new": [], "modified": [], "aged": []}
    for game, category in order:
        game_dir = day_dir(run.day, game)
        try:
            listed = _set_list(game_dir / "groups.json")
            have = _kept_sets(game_dir / PRODUCTS_PART)
            last = {
                gid: _asked(line)
                for gid, line in _lines(_latest_products(game)).items()
            }
        except (OSError, net.FetchError, zstd.ZstdError) as e:
            res.unkept.append((game, str(e)))
        else:
            for gid, on in sorted(listed.items()):
                why = (
                    None
                    if gid in have
                    else _why_due(last.get(gid), on, run.stamp - res.age)
                )
                if why is not None:
                    queues[why].append(
                        _Due(game, category, gid, why, on, last.get(gid))
                    )
    aged = sorted(
        queues["aged"], key=lambda due: due.last.fetched if due.last else run.stamp
    )
    return [*queues["new"], *queues["modified"], *aged]


def _age(log: list[dict[str, Any]]) -> timedelta:
    """Learn from the log how long a set's products go unasked before being asked again.

    Each products entry says the age it ran with. Starting from the first in the log, a
    sweep that found a set it asked again changed brings the age back to AGE; QUIET of
    sweeps that asked sets again and found none changed doubles it, up to AGE_MOST.
    """
    age, since, asked = AGE, None, 0
    for entry in log:
        at = runs.parse(str(entry.get("at", "")))
        if entry.get("list") == PRODUCTS and at is not None:
            if since is None:
                days = entry.get("age_days")
                age = (
                    timedelta(days=days) if isinstance(days, int) and days > 0 else AGE
                )
                since = at
            aged = entry.get("aged")
            asked += aged if isinstance(aged, int) else 0
            if entry.get("changed"):
                age, since, asked = AGE, at, 0
            elif at - since >= QUIET and asked:
                age, since, asked = min(age * 2, AGE_MOST), at, 0
    return age


def _price_day(log: list[dict[str, Any]]) -> int:
    """Return the most requests a price day took, each day's runs together.

    Only the last lateness.LEAST_GAPS days logged are read.
    """
    by_day: dict[str, int] = {}
    for entry in log:
        n = entry.get("requests")
        if entry.get("list") == DAY and isinstance(n, int):
            made = str(entry.get("made"))
            by_day[made] = by_day.get(made, 0) + n
    return max(
        (by_day[made] for made in sorted(by_day)[-lateness.LEAST_GAPS :]), default=0
    )


def _share(run: _Run, log: list[dict[str, Any]]) -> int:
    """Return the requests products may ask.

    It is what DAILY_REQUESTS leaves after every request asked today (UTC), less, while
    today's prices are still to come, room for them: the most a price day took lately
    (_price_day, or this run's, if more), and the last day's checks.
    """
    now = run.clock()
    room = DAILY_REQUESTS - run.spent()
    if run.day < now.astimezone(UTC).date():
        since = now - timedelta(days=1)
        checks = sum(1 for when, _ in watching.checks(log, CHECKED) if when >= since)
        room -= max(_price_day(log), run.snap.requests) + checks
    return max(room, 0)


def _product(due: _Due, run: _Run, res: Products) -> bool:
    """Ask for one set's products and append them to its game's part file for the day.

    A set that fails is asked again the next day; no answer at all, or a pause, says so
    in res.

    Returns:
        Whether they were kept.
    """
    time.sleep(run.delay)
    res.asked += 1
    fetched = run.clock()
    reply: net.Reply | None = None
    try:
        reply = run.fetch(f"{BASE}/tcgplayer/{due.category}/{due.gid}/products")
        # null: no products file (404).
        response = "null" if reply is None else _one_line(reply.body)
        modified = (
            None if reply is None else http_date(reply.headers.get("last-modified"))
        )
        _append(
            day_dir(run.day, due.game) / PRODUCTS_PART,
            due.gid,
            fetched,
            modified,
            response,
            due.on,
        )
    except HALTS as e:
        res.silent, res.throttled = str(e), isinstance(e, net.Throttled)
        return False
    except net.FetchError as e:
        name = f"{due.game}/{due.gid}-products.json"
        aside = e if reply is None else _broken(name, reply, str(e), run.clock())
        res.failed.append(
            (due.game, due.gid, str(aside).removesuffix(", asked again next run"))
        )
        return False
    except OSError as e:
        res.failed.append((due.game, due.gid, str(e)))
        return False
    if due.why == "new":
        res.new += 1
    elif due.why == "modified":
        res.modified += 1
    else:
        res.aged += 1
        res.changed += (
            due.last is not None
            and hashlib.sha256(response.encode()).hexdigest() != due.last.sha256
        )
    return True


def _products(games: dict[str, str] | None, run: _Run) -> None:
    """Ask for each set's products as the module says, as one step.

    The sets due are asked in order as far as the day's requests go, and each game's
    list is kept once none of its sets is due.
    """
    _finish_product_days(run)
    order = _product_games(games, run)
    if not order:
        return
    log = watching.read(STORE, run.clock()).entries
    res = run.snap.products = Products(runs.name(run.stamp), age=_age(log))
    step = run.tracker.step("tcgcsv products", unit="sets")
    if run.silent:
        res.silent, res.throttled = run.silent, run.silent == PAUSED
        step.fail(run.silent)
        return
    queue = _queue(order, run, res)
    res.due, share = len(queue), _share(run, log)
    step.update(0, len(queue))
    left = {game: 0 for game, _ in order}
    for due in queue:
        left[due.game] += 1
    for n, due in enumerate(queue):
        if res.asked >= share:
            res.owed = len(queue) - n
            break
        if _product(due, run, res):
            left[due.game] -= 1
        if res.silent:
            break
        step.update(n + 1)
    unkept = {game for game, _ in res.unkept}
    done = [game for game, _ in order if not left[game] and game not in unkept]
    _keep_products(done, run, res)
    _said(res, step)


def _keep_products(games: list[str], run: _Run, res: Products) -> None:
    """Keep the day's list of each game whose sets are all asked, counted in res."""
    for game in games:
        game_dir = day_dir(run.day, game)
        if (game_dir / PRODUCTS_PART).exists():
            try:
                _finish_products(game_dir, run.stamp)
            except (OSError, zstd.ZstdError) as e:
                res.unkept.append((game, str(e)))
            else:
                res.kept.append(game)


def _said(res: Products, step: Step) -> None:
    """End the products step: failed if a set or list fails, warned if sets are owed."""
    asked = f"{count(res.asked, 'set')} asked"
    if res.asked < res.due:
        asked = f"{res.asked:,} of {res.due:,} sets asked"
    kinds = [f"{res.new:,} new"] if res.new else []
    kinds += [f"{res.modified:,} with a new modifiedOn"] if res.modified else []
    if res.aged:
        unasked = count(res.age.days + 1, "day")
        kinds.append(
            f"{res.aged:,} not asked for {unasked}, {res.changed:,} of those changed"
        )
    said = [f"{asked} ({', '.join(kinds)})" if kinds else asked]
    if not res.due:
        said = ["no sets due"]
    if res.silent:
        who = "tcgcsv asked for a pause" if res.throttled else "tcgcsv gave no answer"
        said.append(f"{who} ({res.silent}), the rest asked at the next day's run")
    elif res.failed:
        game, gid, why = res.failed[0]
        more = (
            f", and {count(len(res.failed) - 1, 'more set')}"
            if len(res.failed) > 1
            else ""
        )
        said.append(
            f"{game} set {gid} failed ({why}){more}, asked again at the next day's run"
        )
    if res.owed:
        said.append(
            f"{res.owed:,} owed: today's requests are spent, so the next day's run "
            "asks them"
        )
    said += [f"{game}'s products not kept ({why})" for game, why in res.unkept]
    if res.due or res.kept:
        said.append(f"{count(len(res.kept), 'game')} kept")
    if res.silent or res.failed or res.unkept:
        step.fail("; ".join(said))
    else:
        (step.warn if res.owed else step.ok)("; ".join(said))


def snapshot(
    games: dict[str, str] | None = None,
    delay: float = 0.1,
    fetch: Fetch = _get,
    tracker: Tracker = SILENT,
    stamp: datetime | None = None,
    clock: Callable[[], datetime] | None = None,
) -> Snapshot:
    """Keep today's price files for every category tcgcsv carries but SKIPPED.

    Nothing already kept is asked for.

    "Today" is tcgcsv's last-updated date. A finished game costs no request, and neither
    does the day's category list once kept. Each game asked for is a step on the
    tracker; the ones already finished beyond GAMES share one line. A game keeps each
    set as it arrives, so the next run of the day asks only for the sets it lacks, and
    one that would take the run past DAILY_REQUESTS waits. Once tcgcsv gives no answer
    or asks for a pause, the rest of its games fail without being asked. Games an
    earlier day left unfinished are finished as they stood. Then each set's products are
    asked, as far as the day's requests go (_products). Every request is counted under
    its UTC day, by every run (requests_on), and the budget is the day's.

    Args:
        games: Code to category name, to keep just those games.
        delay: The pause before each request after the day's first two (tcgcsv asks for
            ~100 ms).
        fetch: Asks for one URL.
        tracker: Shows each game as a step.
        stamp: last-updated.txt when it was just read; it counts as the run's first
            request.
        clock: The time now.

    Returns:
        What the run kept, and what it couldn't.
    """
    clock = clock or times.now
    fetch = _counted(fetch, clock)
    stamp = stamp or last_updated(fetch, clock)
    snap = Snapshot(day=stamp.date(), requests=1)
    run = _Run(fetch, delay, tracker, snap, snap.day, stamp, clock)
    try:
        _games(games, run, stamp)
        _products(games, run)
    finally:
        _finish_days(run)
    return snap


def _games(games: dict[str, str] | None, run: _Run, stamp: datetime) -> None:
    """Ask for each unfinished game day: the named games, then every other category."""
    snap, tracker = run.snap, run.tracker
    named = GAMES if games is None else games
    todo = []
    for game in named:
        if finished(day_dir(snap.day, game)):
            snap.skipped.append(game)
            tracker.step(f"tcgcsv {game}").ok(f"already have {snap.day}")
        else:
            todo.append(game)
    if not todo and games is not None:
        return
    cats = _categories(snap, run.fetch, run.clock)
    _keep_stamp(stamp)
    ids = resolve(cats, named)
    for game in todo:
        _game(game, ids.get(game), named[game], run)
    if games is None:
        others = {
            game: cid
            for game, cid in sorted(kept(cats).items())
            if cid not in ids.values()
        }
        stored = [game for game in others if finished(day_dir(run.day, game))]
        if stored:
            snap.skipped.extend(stored)
            tracker.step(f"tcgcsv {count(len(stored), 'more game')}").ok(
                f"already have {run.day}"
            )
        for game, cid in others.items():
            if game not in stored:
                _game(game, cid, game, run)


def watch(
    games: dict[str, str] | None = None,
    delay: float = 0.1,
    fetch: Fetch = _get,
    tracker: Tracker = SILENT,
    clock: Callable[[], datetime] = times.now,
    always: bool = False,
) -> Watched:
    """Fetch tcgcsv's day when a new one has come (snapshot).

    last-updated.txt is asked for when riffle.watch.cadence says the next day is due, or
    always (the sync). A day not yet whole is asked for at every run until it is. Every
    check, every day fetched, and each run's products are logged. A run that finds
    tcgcsv's lock held asks nothing.

    Args:
        games: Code to category name, to keep just those games.
        delay: The pause before each request after the day's first two.
        fetch: Asks for one URL.
        tracker: Shows each step.
        clock: The time now.
        always: Ask whether a new day has come, whatever the cadence says.

    Returns:
        Whether it asked, and the day fetched.
    """
    res = Watched()
    with watching.held(STORE, clock) as mine:
        if not mine:
            res.busy = True
            tracker.step("tcgcsv").ok("another run is asking for it")
            return res
        now = clock()
        got = watching.read(STORE, now, keep=True)
        log = got.entries
        if not always and _whole(log) is not False:
            busy = watching.longest(log, DAY, now, lateness.WINDOW)
            online = watching.online(log, CHECKED, got.online.get(CHECKED))
            res.plan = cadence.plan(
                made(), watching.checks(log, CHECKED), now, busy, online
            )
            if not res.plan.ask:
                tracker.step("tcgcsv").ok(watching.waiting(res.plan, "day"))
                return res
        res.asked = True
        entry = {"at": watching.at(now), "list": CHECKED}
        try:
            stamp = last_updated(_counted(fetch, clock), clock)
        except (net.FetchError, OSError) as e:
            watching.log(STORE, entry | {"result": "failed", "why": str(e)})
            tracker.step("tcgcsv").fail(str(e))
            return res
        if _whole(log) == runs.name(stamp):
            watching.log(STORE, entry | {"result": "same", "made": runs.name(stamp)})
            said = f"no new day since the one made {times.shown(stamp)}"
            if res.plan is not None and res.plan.learning:
                said = f"{said}; {watching.learning(res.plan)}"
            tracker.step("tcgcsv").ok(said)
            return res
        watching.log(STORE, entry | {"result": "new", "made": runs.name(stamp)})
        started = time.monotonic()
        day: dict[str, Any] = {"list": DAY, "made": runs.name(stamp), "result": "short"}
        try:
            res.snap = snapshot(games, delay, fetch, tracker, stamp, clock)
        except (net.FetchError, OSError) as e:
            tracker.step("tcgcsv").fail(str(e))
        else:
            whole = not res.snap.failed and res.snap.refreshed is None
            day |= {
                "result": "whole" if whole else "short",
                "requests": res.snap.requests,
            }
        seconds = round(time.monotonic() - started, 1)
        watching.log(STORE, {"at": watching.at(clock())} | day | {"seconds": seconds})
        if res.snap is not None and res.snap.products is not None:
            watching.log(
                STORE, {"at": watching.at(clock())} | _logged(res.snap.products)
            )
    return res


def _logged(res: Products) -> dict[str, Any]:
    """Return a run's products step as its log entry says it.

    It holds the sets due and asked, by why, those the sweep caught changed, and the age
    it ran with, which _age learns from.
    """
    counts = ("due", "asked", "new", "modified", "aged", "changed", "owed")
    entry: dict[str, Any] = {"list": PRODUCTS, "made": res.made} | {
        name: getattr(res, name) for name in counts
    }
    return (
        entry
        | {"failed": len(res.failed), "kept": len(res.kept), "age_days": res.age.days}
        | ({"silent": res.silent} if res.silent else {})
        | ({"throttled": True} if res.throttled else {})
    )


def _whole(log: list[dict[str, Any]]) -> str | bool | None:
    """Return the stamp of the last day the log fetched whole.

    Returns:
        The stamp; False when a new day has been asked for since and isn't whole yet;
        None when the log has fetched none.
    """
    last: str | bool | None = None
    for entry in log:
        if entry.get("list") == CHECKED and entry.get("result") == "new":
            last = False
        elif entry.get("list") == DAY:
            last = entry.get("made") if entry.get("result") == "whole" else False
    return last
