"""Every whole store price list Card Kingdom and Mana Pool publish.

Card Kingdom publishes everything it sells and buys as JSON lists, without a key:

    https://api.cardkingdom.com/api/v2/pricelist
        every single: {"meta": {"created_at", "base_url"}, "data": [{"id", "sku",
        "scryfall_id", "url", "name", "variation", "edition", "is_foil", "price_retail",
        "qty_retail", "price_buy", "qty_buying", "condition_values": {"nm_price",
        "nm_qty", "ex_price", "ex_qty", "vg_price", "vg_qty", "g_price", "g_qty"}}]}
    https://api.cardkingdom.com/api/sealed_pricelist
        every sealed product: {"meta", "data": [{"id", "url", "name", "edition",
        "price_retail", "qty_retail", "price_buy", "qty_buying",
        "ships_internationally"}]}

A single's row is one SKU: a printing in one finish (is_foil is the string "true" or
"false"; etched is a variation containing "Etched"), with its Near Mint price and copies
in stock (price_retail, qty_retail), the same for each condition, and what Card Kingdom
pays and how many it wants. Prices are decimal strings in USD. scryfall_id is the
printing, but it's missing on some rows and repeats on others (a double-faced token has
one per back), so it isn't a unique key. The response is sometimes wrapped in
<html><head></head><body> ... </body></html>.

Mana Pool, a US marketplace, publishes its prices the same way, as {"data": [...]}:

    https://manapool.com/api/v1/prices/singles
        a row per printing: "scryfall_id", "tcgplayer_product_id", "set_code", "number",
        "available_quantity", "price_market" and "price_market_foil", and "price_cents"
        (the cheapest copy), "price_cents_nm", and "price_cents_lp_plus" (Lightly Played
        or better), each also with "_foil" and "_etched"
    https://manapool.com/api/v1/prices/variants
        a row per printing, language, condition, and finish: "language_id",
        "condition_id", "finish_id", "low_price", "available_quantity"
    https://manapool.com/api/v1/prices/sealed
        a row per sealed product

Its prices are integer cents in USD.

Each list says when the store made it, in the meta it opens with: Card Kingdom's
created_at ("2026-09-27 13:08:38", no zone; read as Pacific time, where Card Kingdom is,
until a list shows otherwise) and Mana Pool's as_of (UTC, "2026-09-27T20:23:47.529Z"). A
time that names no zone is read as riffle.sources.cardkingdom.local reads it: in the
hour the clocks go back, or one they skip, the earlier reading is taken and the step
warns. A list that says it was made more than SLACK after it was fetched isn't kept
under that stamp: it's set aside, and its step fails.

Card Kingdom makes a new list every few hours and Mana Pool about every half hour, and a
list not caught is gone, so every list is kept (riffle.runs): the run's first whole,
twice, and each later one as a difference against it, under the UTC time the store made
it:

    <data_dir>/<store>/lists/<list>/<base's stamp>/...

`riffle watch <store>` asks for each of a store's lists once; its launchd job runs every
5 minutes, and the sync does the same. One request a list: it carries the ETag of the
list last kept, so Mana Pool answers 304 when nothing's new, and Card Kingdom, which
sends no ETag, is hung up on once the list's first bytes show its stamp is kept. A list
whose ETag has changed with its stamp already kept is read whole and compared with the
one kept before its ETag is taken (riffle.watch.watching.again): one with other rows is
set aside. A list comes gzipped, a seventh of its size, and is kept unpacked. Every
check goes in <store>/watch/<month>.jsonl: when, which list, what came, and for each
list kept its stamp, file, size, and the SHA-256 of the list and of the file kept, which
riffle.ops.checks checks.

One run at a time a store: a run that finds the store's lock held asks nothing. A list
with no rows (its own "data" null or []) keeps nothing and is asked for again next run
(riffle.ingest.remote._empties). A list with no readable stamp, or one that doesn't read
back as written, is set aside, named by when it was fetched, and its step fails so
someone looks:

    <data_dir>/<store>/aside/<list>-<UTC time>.json.gz

Once a store gives no answer at all, its other lists fail without asking. Until
2026-09-29 Riffle kept one list a day, under the day its stamp says on the store's
clock; those stay:

    <data_dir>/<store>/daily/<day>/<list>.json.gz

Headers, retries, and 429 handling: riffle.net.
"""

import gzip
import shutil
import zlib
from collections.abc import Callable
from dataclasses import dataclass
from datetime import UTC, date, datetime, timedelta
from functools import partial
from pathlib import Path
from typing import Any
from zoneinfo import ZoneInfo

from riffle import net, runs, times
from riffle.common import hashing
from riffle.common.files import replacing
from riffle.config import data_dir
from riffle.ingest.remote import _empties as empties
from riffle.progress import SILENT, Step, Tracker
from riffle.sources import bodies
from riffle.sources.cardkingdom import local
from riffle.sources.contract import Stamp
from riffle.watch import watching
from riffle.watch.watching import Watch

# Card Kingdom's, sometimes.
WRAPPER = (b"<html><head></head><body>", b"</body></html>")
# Bytes read at each end of a list.
HEAD = 4096
# Clocks disagree a little: a stamp this far past its fetch is fine.
SLACK = timedelta(minutes=5)
PACIFIC = ZoneInfo("America/Los_Angeles")


@dataclass(frozen=True)
class PriceList:
    """One price list a store publishes, and how Riffle keeps it."""

    # The folder under data_dir.
    store: str
    # Its folder under lists/, and its file in each day's folder of daily/.
    name: str
    # The progress step.
    label: str
    url: str
    # The key in the list's meta saying when the store made it.
    stamp: str
    # The store's clock: its day, and its stamp's zone when the stamp names none.
    zone: ZoneInfo
    zone_name: str

    @property
    def served(self) -> str:
        """Return its name as served, for messages: the last part of its URL."""
        return self.url.rsplit("/", 1)[-1]


CARD_KINGDOM = (
    PriceList(
        "cardkingdom",
        "singles",
        "Card Kingdom singles",
        "https://api.cardkingdom.com/api/v2/pricelist",
        "created_at",
        PACIFIC,
        "Pacific time",
    ),
    PriceList(
        "cardkingdom",
        "sealed",
        "Card Kingdom sealed",
        "https://api.cardkingdom.com/api/sealed_pricelist",
        "created_at",
        PACIFIC,
        "Pacific time",
    ),
)
MANA_POOL = tuple(
    PriceList(
        "manapool",
        name,
        f"Mana Pool {name}",
        f"https://manapool.com/api/v1/prices/{name}",
        "as_of",
        ZoneInfo("UTC"),
        "UTC",
    )
    for name in ("singles", "variants", "sealed")
)

# net.fetch_new
Fetch = Callable[..., net.Fetched | None]


def lists_dir(plist: PriceList) -> Path:
    """Return where a list is kept, by the run rule."""
    return data_dir() / plist.store / "lists" / plist.name


def _shown(path: Path) -> str:
    return path.relative_to(data_dir()).as_posix()


def _edge(path: Path, size: int, end: bool) -> bytes:
    with path.open("rb") as f:
        if end:
            f.seek(max(0, path.stat().st_size - size))
        return f.read(size)


def check(path: Path, what: str) -> bytes:
    """Check that a file looks like a whole price list.

    Return its first bytes, unwrapped.

    A whole list is one JSON object with a "data" key near its start, complete to its
    closing brace. It's read at both ends only; a list is tens of megabytes.

    Raises:
        net.FetchError: It doesn't look like one.
    """
    head, tail = (
        _edge(path, HEAD, end=False).lstrip(),
        _edge(path, HEAD, end=True).rstrip(),
    )
    if head.startswith(WRAPPER[0]) and tail.endswith(WRAPPER[1]):
        head, tail = (
            head.removeprefix(WRAPPER[0]).lstrip(),
            tail.removesuffix(WRAPPER[1]).rstrip(),
        )
    if not head.startswith(b"{") or b'"data"' not in head or not tail.endswith(b"}"):
        raise net.FetchError(f"{what}: not the expected JSON")
    return head


def stamped(head: bytes, plist: PriceList) -> Stamp | None:
    """Return when the store made a list, from its first bytes, and how that was read.

    The stamp is read only from the meta the list opens with
    (riffle.sources.bodies.first_object), on the store's clock when it names no zone
    (riffle.sources.cardkingdom.local). None when there's none to read.
    """
    meta = bodies.first_object(head.lstrip().removeprefix(WRAPPER[0]), "meta")
    found = meta.get(plist.stamp)
    return local(found, plist.zone.key) if isinstance(found, str) else None


def made(head: bytes, plist: PriceList) -> datetime | None:
    """Return when the store made a list, from its first bytes (stamped).

    Return None when there's none.
    """
    found = stamped(head, plist)
    return None if found is None else found.at


def day_of(at: datetime, plist: PriceList) -> date:
    """Return the day of a list made at `at`: its date on the store's clock."""
    return at.astimezone(plist.zone).date()


def kept_made(path: Path, plist: PriceList) -> datetime | None:
    """Return when a list kept whole in daily/ was made, from its first bytes.

    None if it can't be read or has no stamp.
    """
    try:
        with gzip.open(path) as f:
            return made(f.read(HEAD), plist)
    except (OSError, EOFError, zlib.error):
        return None


def fetched(path: Path) -> datetime | None:
    """Return when a gzipped file Riffle kept was fetched, from its gzip header's time.

    The time is written as it was kept, so it survives a copy. None if it can't be read
    or holds none.
    """
    try:
        with gzip.open(path) as f:
            f.read(1)
            stamp = f.mtime
    except (OSError, EOFError, zlib.error):
        return None
    return datetime.fromtimestamp(stamp, UTC) if stamp else None


def _set_aside(fresh: Path, plist: PriceList, at: datetime) -> Path:
    """Gzip a fetched list into the aside folder, whole and synced or not at all."""
    dest = watching.aside(plist.store, plist.name, ".json.gz", at)
    try:
        with (
            replacing(dest) as part,
            fresh.open("rb") as f,
            gzip.open(part, "wb") as out,
        ):
            shutil.copyfileobj(f, out)
    except BaseException:
        dest.unlink(missing_ok=True)
        raise
    return dest


def _put(fresh: Path, plist: PriceList, now: datetime) -> Callable[[], str]:
    """Return how a list fetched at now is set aside.

    It's gzipped (_set_aside), and named relative to the data folder.
    """
    return lambda: _shown(_set_aside(fresh, plist, now))


def _broken(
    plist: PriceList,
    fresh: Path,
    got: net.Fetched,
    at: datetime | None,
    now: datetime,
    why: str,
) -> watching.Broken:
    """Return the error for a list fetched whole that can't be kept.

    Such a list is set aside gzipped, once per publish.

    See riffle.watch.watching.broken. The publish is named by its stamp when its first
    bytes hold one, else its ETag.
    """
    publish = runs.name(at) if at else got.etag
    return watching.broken(
        plist.store,
        plist.name,
        publish,
        fresh,
        plist.name,
        now,
        why,
        _put(fresh, plist, now),
        got.unpacked,
    )


def _one(
    plist: PriceList, fetch: Fetch, tags: dict[str, str], now: datetime, step: Step
) -> dict[str, Any]:
    """Ask for one list and keep it if it's new, and return the log entry.

    End step saying what came.
    """
    folder = lists_dir(plist)
    have = runs.kept(folder)
    etag = tags.get(plist.name)

    def known(head: bytes) -> bool:
        # A list sent an ETag that answers 200 has changed from that ETag's: it's read
        # whole.
        at = made(head, plist)
        return etag is None and at is not None and runs.name(at) in have

    fresh = folder.parent / f"{plist.name}.new"
    try:
        fresh.parent.mkdir(parents=True, exist_ok=True)
        got = fetch(
            plist.url,
            fresh,
            known,
            etag=etag,
            accept="application/json",
            progress=step.update,
        )
        if got is None:
            raise net.FetchError(f"{plist.served}: HTTP 404")
        if got.status == "unchanged":
            step.ok("no new list since the last one kept")
            return {"result": "unchanged"}
        if got.status == "known":
            at = made(got.head, plist)
            # known() found it.
            assert at is not None  # noqa: S101
            # Hung up on, so its body was never compared: its ETag isn't taken.
            step.ok(f"have the list made {times.shown(at)}")
            return {"result": "known", "made": runs.name(at)}
        return _keep(plist, fresh, got, tags, now, step)
    finally:
        fresh.unlink(missing_ok=True)


def _stamp(
    plist: PriceList, head: bytes, fresh: Path, got: net.Fetched, now: datetime
) -> Stamp:
    """Return when a list fetched whole at now says the store made it.

    Read it from the list's first bytes (stamped).

    Raises:
        watching.Broken: It says no time, or one more than SLACK after now, so its clock
            isn't the one it's read on.
    """
    stamp = stamped(head, plist)
    if stamp is None:
        raise _broken(
            plist, fresh, got, None, now, f"{plist.served}: no {plist.stamp} in it"
        )
    if stamp.at - now > SLACK:
        late = (
            f"{plist.served} says it was made at {times.shown(stamp.at)}, after it was "
            f"fetched, so its clock isn't {plist.zone_name}"
        )
        raise _broken(plist, fresh, got, stamp.at, now, late)
    return stamp


def _keep(
    plist: PriceList,
    fresh: Path,
    got: net.Fetched,
    tags: dict[str, str],
    now: datetime,
    step: Step,
) -> dict[str, Any]:
    """Keep a list fetched whole, as a difference or a new run's base."""
    try:
        head = check(fresh, plist.served)
    except net.FetchError as e:
        raise _broken(
            plist, fresh, got, made(_edge(fresh, HEAD, end=False), plist), now, str(e)
        ) from e
    key = f"{plist.store}/{plist.name}"
    body = fresh.read_bytes()
    if bodies.rows(bodies.unwrapped(body, WRAPPER), "data")[1]:
        empties.report(step, key, "empty list", now)
        return {"result": "empty"}
    empties.clear(key, now)
    stamp = _stamp(plist, head, fresh, got, now)
    at = stamp.at
    folder = lists_dir(plist)
    if runs.name(at) in runs.kept(folder):
        said = f"have the list made {times.shown(at)}"
        sha256 = hashing.sha256(body)
        entry = watching.again(
            plist.store,
            folder,
            runs.name(at),
            sha256,
            fresh,
            plist.name,
            now,
            step,
            said,
            _put(fresh, plist, now),
        )
        if got.etag:
            tags[plist.name] = got.etag
        return entry
    try:
        kept = runs.keep(folder, at, body)
    except runs.Unverified as e:
        dest = _set_aside(fresh, plist, now)
        raise runs.Unverified(f"{e}; the list is kept aside as {_shown(dest)}") from e
    if got.etag:
        tags[plist.name] = got.etag
    notes = list(kept.notes)
    if "clocks changed" in stamp.basis:
        notes.append(
            f"its {plist.stamp} names no zone and falls in an hour the clocks changed: "
            "read as the earlier"
        )
    note = (
        f"kept the list made {times.shown(at)}, {watching.size(kept.size)}: "
        f"{watching.how(kept)}"
    )
    watching.end(step, note, notes)
    return watching.record(kept)


def watch(
    lists: tuple[PriceList, ...],
    fetch: Fetch = net.fetch_new,
    tracker: Tracker = SILENT,
    clock: Callable[[], datetime] = times.now,
) -> Watch:
    """Ask for each of a store's lists at every run and keep each new one.

    Each list is its own step.

    See riffle.watch.watching.many. A list that fails keeps nothing and is asked for
    again next run, a copy fetched whole set aside once a publish (_broken); after one
    gets no answer at all, the rest fail without asking. A run that finds the store's
    lock held asks nothing.
    """
    listed = [
        watching.Listed(p.name, p.label, lists_dir(p), partial(_one, p, fetch))
        for p in lists
    ]
    source = lists[0].label.rsplit(" ", 1)[0]
    return watching.many(lists[0].store, source, listed, tracker, clock, always=True)
