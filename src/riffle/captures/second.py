"""The second capture, from this machine: what it is told, and what it kept, brought in.

Some feeds cannot be asked again: a price list is replaced by the next and the old one
is gone. A small collector on another network covers these while this machine cannot. It
is told how each such feed stands (``standing``) and asks a feed itself only once this
machine has missed it. What it gets it keeps in a bucket of its own, computing nothing:
the body as it came, and beside it the exchange it came in.

Nothing in the bucket is ever written twice or removed by this machine, which only reads
it. So each try of a slot has objects of its own, and a try cut short harms no later
one.

``reconcile`` reads a folder that holds the bucket's objects and brings them into the
store through the one writer, with the capturer ``worker``. For each slot the second
capture acted on, one of five things is true, and the report says which:

    reef only
        it failed, and this machine asked the feed in the slot all the same
    imported
        only it has the feed for the slot: its capture is written
    same
        both have the feed, with the same content: nothing is written
    differ
        both have the feed, and the content differs: both are kept, and it is told
    lost
        neither has it: an attempt line says so, and it is told

What has been dealt with is moved under ``reconciled`` in the folder, so a second
reading finds nothing to do and the caller knows what not to copy from the bucket again.
Anything that could not be dealt with stays where it is and is named, and after two days
it is told.

The layout of the bucket, and so of the folder:

    captures/<source>/<feed>/<slot>/<try>/body
        the body as the second capture got it
    captures/<source>/<feed>/<slot>/<try>/exchange.json
        the exchange; written last
    misses/<source>/<feed>/<slot>/<try>.json
        a try that kept nothing
    reconciled/...
        in the folder only: what is dealt with

A feed's name is percent-encoded in a key. A slot is named by its first moment and a try
by the tick of the second capture's timer it was made on, each written as
``20261202T120000Z``.
"""

import itertools
import shutil
from collections.abc import Iterator, Mapping, Sequence
from dataclasses import dataclass, field
from datetime import datetime, timedelta
from fnmatch import fnmatchcase
from pathlib import Path
from typing import Any

from riffle.captures import log, places, reading, shadow
from riffle.captures.index import Capture, Index
from riffle.captures.log import Attempt
from riffle.captures.reading import View
from riffle.captures.writing import Writer
from riffle.common import files, hashing, times
from riffle.common.errors import Locked, RiffleError, Unreadable
from riffle.common.files import Layout
from riffle.sources import Outcome, cadence, lateness
from riffle.sources.contract import Feed, Request
from riffle.sources.definition import Definition
from riffle.sources.http import Exchange, Undecodable, decoded

WORKER = "worker"
"""The second capture, on another network."""
CAPTURES, MISSES, RECONCILED = "captures", "misses", "reconciled"
EXCHANGE, BODY = "exchange.json", "body"
OLD = timedelta(days=2)
"""How long something may wait in the bucket before a person is told."""
ENCODING = ("content-encoding", "content-length", "transfer-encoding")
MOVED = "X-Archive-Orig-"
"""What precedes the name of a header that described the body before it was decoded."""
BEGINNING = 4096
"""How much of a body is read to see whether it is in the encoding its headers name."""


class BadCover(RiffleError):
    """A source's list of feeds for the second capture is not of the right shape."""


@dataclass(frozen=True)
class Via:
    """How to find a feed's address, when another feed of the source names it.

    The other feed is a JSON document. In its list under ``list``, the first entry whose
    fields equal ``where`` gives the address, under the first of ``keys`` it has as
    text.
    """

    feed: str
    list: str
    where: Mapping[str, str]
    keys: tuple[str, ...]


@dataclass(frozen=True)
class Cover:
    """One rule of a source's table: feeds the second capture covers.

    The feeds are given by a pattern of their names.
    """

    feed: str
    via: Via | None = None


def covers(listed: Sequence[Mapping[str, Any]] | None) -> tuple[Cover, ...]:
    """Read a source's ``second_capture`` list, as its table holds it.

    Raises:
        BadCover: An entry is not a rule.
    """
    try:
        rules = []
        for entry in listed or ():
            via = entry.get("via")
            rules.append(
                Cover(
                    str(entry["feed"]),
                    via
                    and Via(
                        str(via["feed"]),
                        str(via["list"]),
                        dict(via["where"]),
                        tuple(via["keys"]),
                    ),
                )
            )
        return tuple(rules)
    except (AttributeError, KeyError, TypeError, ValueError) as e:
        raise BadCover(
            "a second_capture entry is not a rule: it has no feed, or half a via "
            f"({e!r})"
        ) from e


@dataclass(frozen=True)
class Standing:
    """How one feed stands, as the second capture is told it."""

    source: str
    feed: str
    url: str
    accept: str
    hosts: tuple[str, ...]
    checked: datetime
    """When this machine last asked the feed without the attempt failing."""
    due_by: datetime
    """When, with no newer check on record, this machine has missed the feed."""
    every: timedelta
    """How far apart the second capture asks while this machine goes on missing it."""
    not_before: datetime | None = None
    """When the source asked not to be asked before, if that is still to come."""
    via: Mapping[str, Any] | None = None

    def entry(self) -> dict[str, Any]:
        """Return the feed's entry of the heartbeat."""
        return {
            "source": self.source,
            "feed": self.feed,
            "url": self.url,
            "accept": self.accept,
            "hosts": list(self.hosts),
            "checked": times.stamp(self.checked),
            "not_before": None
            if self.not_before is None
            else times.stamp(self.not_before),
            "due_by": times.stamp(self.due_by),
            "every_seconds": int(self.every.total_seconds()),
            "via": self.via,
        }


def life(made: Sequence[datetime]) -> timedelta:
    """Return the shortest a feed's publishes have lately lived.

    That is its shortest gap of the last 30 days.

    Args:
        made: When its publishes were made, oldest first, with two at least.
    """
    gaps = [(b - a, b) for a, b in itertools.pairwise(made)]
    return min(gap for gap, end in gaps if end >= made[-1] - lateness.WINDOW)


def paused(
    layout: Layout, source: str, now: datetime
) -> tuple[dict[str, datetime], datetime | None]:
    """Return a source's waits still to come: each feed's, and the whole source's."""

    def data(name: str) -> dict[str, Any]:
        held = files.read_json(layout.state(source) / name, {})
        return held.get("data", {}) if isinstance(held, dict) else {}

    try:
        feeds = {feed: times.parse(at) for feed, at in data("not_before.json").items()}
        until = data("pace.json").get("paused_until")
        whole = None if until is None else times.parse(until)
    except (TypeError, ValueError, AttributeError) as e:
        raise Unreadable(
            layout.state(source), f"holds waits that are not times ({e!r})"
        ) from e
    return {
        feed: at for feed, at in feeds.items() if at > now
    }, whole if whole and whole > now else None


def standing(
    definition: Definition,
    covered: Sequence[Cover],
    *,
    root: Path | None = None,
    now: datetime | None = None,
    every: timedelta,
    beat: timedelta,
) -> list[Standing]:
    """Say how each covered feed of a source stands, from what the store holds for it.

    A feed is left out until it has been asked once and has two publishes on record,
    since until then nothing says how long a publish of it lives.

    Args:
        definition: The source.
        covered: The source's rules for the second capture.
        root: The data directory; the one in use when not given.
        now: The time; the clock's when not given.
        every: How far apart the source's collector is started.
        beat: How far apart the heartbeat is written.
    """
    now = now or times.now()
    layout = files.layout(root)
    held = places.store(layout, definition.store)
    view = View(held, Index.load(held, definition.name), layout.root)
    waits, whole = paused(layout, definition.name, now)
    found = []
    with shadow.asking_nothing(definition, view, lambda: now) as provider:
        listed: list[Feed] = getattr(provider, "feeds", list)()
        for feed in listed:
            rule = next(
                (rule for rule in covered if fnmatchcase(feed.name, rule.feed)), None
            )
            made = sorted(set(view.made(feed.name)))
            checked = view.asked(feed.name)
            if rule is not None and checked is not None and len(made) > 1:
                lives = life(made)
                # Half a life leaves the second capture the other half to ask in. A feed
                # this machine checks rarely is given its own next check, and two
                # heartbeats, first.
                far = cadence.far(made, view.checks(feed.name, now), now, every)
                wait = max(
                    (at for at in (waits.get(feed.name), whole) if at), default=None
                )
                found.append(
                    Standing(
                        source=definition.name,
                        feed=feed.name,
                        url=feed.url,
                        accept=feed.accept,
                        hosts=definition.hosts,
                        checked=checked,
                        due_by=checked + max(lives / 2, far + 2 * beat),
                        every=lives / 2,
                        not_before=wait,
                        via=_via(definition, rule.via),
                    )
                )
    return found


def _via(definition: Definition, via: Via | None) -> dict[str, Any] | None:
    if via is None:
        return None
    index = definition.feed(via.feed)
    return {
        "feed": index.name,
        "url": index.url,
        "accept": index.accept,
        "list": via.list,
        "where": dict(via.where),
        "keys": list(via.keys),
    }


@dataclass
class Reconciled:
    """What reading the second capture's bucket came to."""

    read: int = 0
    """Slots looked at: exchanges and misses."""
    imported: list[str] = field(default_factory=list)
    same: list[str] = field(default_factory=list)
    differ: list[str] = field(default_factory=list)
    reef_only: list[str] = field(default_factory=list)
    lost: list[str] = field(default_factory=list)
    waiting: list[str] = field(default_factory=list)
    """What could not be dealt with and stays in the folder, each with the reason."""
    stuck: list[str] = field(default_factory=list)
    """What has waited more than two days."""
    moved: list[str] = field(default_factory=list)
    """The folder keys of what was dealt with; each is now under ``reconciled``."""

    @property
    def notices(self) -> list[str]:
        """Return what a person should be told, a line each."""
        said = [
            f"this machine and the second capture differ on {slot}; both are kept"
            for slot in self.differ
        ]
        said += [
            f"{slot} was missed by this machine and by the second capture"
            for slot in self.lost
        ]
        return said + [
            f"{what} has waited in the bucket more than two days" for what in self.stuck
        ]


@dataclass(frozen=True)
class _Kept:
    """One exchange the second capture kept, as its ``exchange.json`` describes it."""

    folder: Path
    source: str
    feed: str
    slot: datetime
    every: timedelta
    started: datetime
    finished: datetime
    request: Request
    status_line: str
    headers: tuple[tuple[str, str], ...]
    size: int

    @property
    def name(self) -> str:
        return f"{self.source} {self.feed} from {times.stamp(self.slot)}"


def _pairs(listed: Sequence[Sequence[str]]) -> tuple[tuple[str, str], ...]:
    return tuple((str(name), str(value)) for name, value in listed)


def _kept(path: Path) -> _Kept:
    held = files.read_json(path)
    try:
        request = held["request"]
        return _Kept(
            folder=path.parent,
            source=str(held["source"]),
            feed=str(held["feed"]),
            slot=times.parse(held["slot"]),
            every=timedelta(seconds=float(held["every_seconds"])),
            started=times.parse(held["started"]),
            finished=times.parse(held["finished"]),
            request=Request(
                str(request["method"]), str(request["url"]), _pairs(request["headers"])
            ),
            status_line=(
                f"HTTP/1.1 {int(held['status'])} {held.get('status_text', '')}"
            ).rstrip(),
            headers=_pairs(held["headers"]),
            size=int(held["bytes"]),
        )
    except (KeyError, TypeError, ValueError) as e:
        raise Unreadable(
            path, f"is not an exchange the second capture wrote ({e!r})"
        ) from e


def _exchange(kept: _Kept, body: bytes) -> tuple[Exchange, bool]:
    """Build the exchange as kept, and say whether its body came without its encoding.

    What runs the second capture may take a content encoding off a body before the
    second capture sees it. Such a body does not begin as its headers say it is encoded,
    so the headers that described it as served are set aside.
    """
    try:
        decoded(
            Exchange(kept.request, kept.status_line, kept.headers, body[:BEGINNING]),
            1,
            partial=True,
        )
    except Undecodable:
        headers = tuple(
            (MOVED + name if name.lower() in ENCODING else name, value)
            for name, value in kept.headers
        )
        return Exchange(kept.request, kept.status_line, headers, body), True
    return Exchange(kept.request, kept.status_line, kept.headers, body), False


def _content(exchange: Exchange) -> str:
    """Return the SHA-256 of an answer's content, after content decoding.

    Two encodings of one content then compare equal.
    """
    try:
        return hashing.sha256(decoded(exchange, reading.MOST))
    except Undecodable:
        return hashing.sha256(exchange.body or b"")


class _Reef:
    """What this machine did for one source on its own, read once."""

    def __init__(self, writer: Writer, since: datetime) -> None:
        self.writer = writer
        self.asked: list[Attempt] = []
        for month in writer.store.attempted(writer.source):
            if month >= places.month(since):
                path = writer.store.attempts(writer.source, month)
                lines = path.read_text(encoding="utf-8").splitlines()
                self.asked += [
                    attempt
                    for attempt in (log.parse(line, path) for line in lines)
                    if attempt.capturer != WORKER and not attempt.failed
                ]

    def asked_in(self, feed: str, slot: datetime, every: timedelta) -> bool:
        """Say whether this machine asked a feed in a slot without failing."""
        return any(
            a.feed == feed and slot <= a.started < slot + every for a in self.asked
        )

    def has(self, feed: str, slot: datetime, every: timedelta, content: str) -> bool:
        """Say whether this machine kept that content for a feed in or beside a slot."""
        index = self.writer.index
        near = [
            capture
            for capture in index.feeds.get(feed, ())
            if capture.capturer != WORKER
            and slot - every <= capture.at < slot + 2 * every
        ]
        return any(self._content(capture) == content for capture in near)

    def _content(self, capture: Capture) -> str:
        loaded = reading.load(
            capture, root=self.writer.layout.root, index=self.writer.index
        )
        return hashing.sha256(reading.unpacked(capture, loaded))


def _settle(folder: Path, path: Path, done: Reconciled) -> None:
    """Move something dealt with under ``reconciled``, and note its key."""
    key = path.relative_to(folder)
    to = folder / RECONCILED / key
    to.parent.mkdir(parents=True, exist_ok=True)
    if to.exists():
        shutil.rmtree(to) if to.is_dir() else to.unlink()
    path.rename(to)
    done.moved.append(key.as_posix())


def _slot(text: str) -> datetime:
    return times.parse(
        f"{text[:4]}-{text[4:6]}-{text[6:11]}:{text[11:13]}:{text[13:15]}Z"
    )


def _old(folder: Path, path: Path, slot: str, now: datetime, done: Reconciled) -> bool:
    """Say whether something left in the folder is of a slot begun over two days ago."""
    try:
        return now - _slot(slot) > OLD
    except ValueError:
        done.waiting.append(
            f"{path.relative_to(folder).as_posix()}: its slot's name is not a time"
        )
        return False


def _exchanges(
    folder: Path,
    kept: Sequence[_Kept],
    definition: Definition,
    root: Path | None,
    done: Reconciled,
) -> None:
    with shadow.replaying(definition, WORKER, root) as (writer, provider, now):
        reef = _Reef(writer, min(one.slot for one in kept))
        for one in sorted(kept, key=lambda one: one.started):
            body = (
                (one.folder / BODY).read_bytes()
                if (one.folder / BODY).exists()
                else None
            )
            if body is None or len(body) != one.size:
                done.waiting.append(
                    f"{one.name}: its body is not the {one.size:,} bytes the exchange "
                    "names"
                )
            else:
                now.append(one.started)
                exchange, bare = _exchange(one, body)
                both = reef.asked_in(one.feed, one.slot, one.every)
                if reef.has(one.feed, one.slot, one.every, _content(exchange)):
                    done.same.append(one.name)
                else:
                    listed: list[Feed] = getattr(provider, "feeds", list)()
                    feed = next(
                        (feed for feed in listed if feed.name == one.feed), None
                    )
                    if feed is None:
                        fetched = shadow.unread(
                            exchange, Feed(one.feed, one.request.url), one.started
                        )
                    else:
                        fetched = provider.served(feed, exchange)
                    said = [
                        "kept by the second capture for the slot from "
                        f"{times.stamp(one.slot)}"
                    ]
                    if bare:
                        said.append("the body is as decoded, not as served")
                    if fetched.detail:
                        said.append(fetched.detail)
                    written = writer.exchange(
                        one.feed,
                        fetched,
                        one.started,
                        one.finished,
                        detail="; ".join(said),
                    )
                    if written.capture is None:
                        (done.reef_only if both else done.lost).append(one.name)
                    else:
                        (done.differ if both else done.imported).append(one.name)
                _settle(folder, one.folder, done)


def _misses(
    folder: Path,
    missed: Sequence[Path],
    definition: Definition,
    root: Path | None,
    now: datetime,
    done: Reconciled,
) -> None:
    with Writer(
        files.layout(root), definition.name, definition.store, WORKER, replay=True
    ) as writer:
        reef: _Reef | None = None
        for tries in missed:
            # The last try of a slot says how the slot ended.
            path = max(tries.glob("*.json"))
            held = files.read_json(path)
            try:
                feed = str(held["feed"])
                slot = times.parse(held["slot"])
                every = timedelta(seconds=float(held["every_seconds"]))
                last = times.parse(held["started"])
                status = held.get("status")
                why = str(
                    held.get("error") or (f"HTTP {status}" if status else "no answer")
                )
            except (KeyError, TypeError, ValueError) as e:
                raise Unreadable(
                    path, f"is not a miss the second capture wrote ({e!r})"
                ) from e
            name = f"{definition.name} {feed} from {times.stamp(slot)}"
            key = Path(CAPTURES) / tries.relative_to(folder / MISSES)
            made_good = any(
                any((base / key).glob(f"*/{EXCHANGE}"))
                for base in (folder, folder / RECONCILED)
            )
            if made_good:
                _settle(folder, tries, done)
            elif slot + every > now:
                done.waiting.append(
                    f"{name}: the slot is not over, and the second capture may yet get "
                    "it"
                )
            else:
                reef = reef or _Reef(writer, slot)
                if reef.asked_in(feed, slot, every):
                    done.reef_only.append(name)
                else:
                    writer.attempt(
                        Attempt(
                            source=definition.name,
                            feed=feed,
                            started=last,
                            finished=last,
                            outcome=(
                                Outcome.THROTTLED
                                if status == 429
                                else Outcome.TRANSPORT
                            ).value,
                            capturer=WORKER,
                            status=status if isinstance(status, int) else None,
                            url=str(held.get("url", "")),
                            detail="missed by this machine and by the second capture, "
                            f"whose last try: {why}",
                        )
                    )
                    done.lost.append(name)
                _settle(folder, tries, done)


def _found(folder: Path, part: str, pattern: str) -> Iterator[Path]:
    return iter(sorted((folder / part).glob(pattern)))


def _missed(folder: Path) -> list[Path]:
    """Return the folder of each slot that holds a try that kept nothing."""
    return sorted({path.parent for path in _found(folder, MISSES, "*/*/*/*.json")})


def reconcile(
    definitions: Mapping[str, Definition],
    folder: Path,
    *,
    root: Path | None = None,
    now: datetime | None = None,
) -> Reconciled:
    """Bring what the second capture kept into the store, each thing at most once.

    Args:
        definitions: Every source, by name.
        folder: A folder that holds the bucket's objects, laid out as the bucket is.
        root: The data directory; the one in use when not given.
        now: The time; the clock's when not given.

    Returns:
        What each slot came to, what waits, and the keys that were moved under
        ``reconciled``.
    """
    now = now or times.now()
    done = Reconciled()
    kept, missed = _gathered(folder, done)
    for source in sorted({*kept, *missed}):
        definition = definitions.get(source)
        if definition is None:
            done.waiting.append(f"{source}: there is no source of that name")
        else:
            try:
                if source in kept:
                    _exchanges(folder, kept[source], definition, root, done)
                if source in missed:
                    _misses(folder, missed[source], definition, root, now, done)
            except Locked:
                done.waiting.append(
                    f"{source}: another run is writing it, so its slots wait"
                )
            except Unreadable as e:
                done.waiting.append(str(e))
    _swept(folder, now, done)
    return done


def _gathered(
    folder: Path, done: Reconciled
) -> tuple[dict[str, list[_Kept]], dict[str, list[Path]]]:
    """Read every capture and every slot missed that the bucket holds, by source."""
    kept: dict[str, list[_Kept]] = {}
    for path in _found(folder, CAPTURES, f"*/*/*/*/{EXCHANGE}"):
        done.read += 1
        try:
            one = _kept(path)
            kept.setdefault(one.source, []).append(one)
        except Unreadable as e:
            done.waiting.append(str(e))
    missed: dict[str, list[Path]] = {}
    for tries in _missed(folder):
        done.read += 1
        missed.setdefault(tries.parent.parent.name, []).append(tries)
    return kept, missed


def _swept(folder: Path, now: datetime, done: Reconciled) -> None:
    """Settle tries that kept nothing, and name those left too long to settle here."""
    for began in _found(folder, CAPTURES, "*/*/*/*"):
        if _old(folder, began, began.parent.name, now, done):
            if (began / EXCHANGE).exists():
                done.stuck.append(began.relative_to(folder).as_posix())
            else:
                # A try that was cut short before its exchange was written kept nothing.
                _settle(folder, began, done)
    for tries in _missed(folder):
        if _old(folder, tries, tries.name, now, done):
            done.stuck.append(tries.relative_to(folder).as_posix())
