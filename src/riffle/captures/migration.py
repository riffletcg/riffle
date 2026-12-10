"""Bring the earlier collectors' data directory into the capture store.

Every file under the old directory is matched against a table of rules, first match
wins, and each rule gives its files one fate:

- ``migrated``: written as a record through the one writer, with the times the file's
  name or the old log gives it.
- ``attempts``: an old log, written as attempt lines. What the old log never recorded
  stays empty, and each line's detail names the file and the old log's own word for what
  came.
- ``state``: carried, as it is, into ``state/<source>/migrated/``. No old state file is
  turned into a state file the new collectors read.
- ``archived only``: left in the old directory, with the reason.
- ``not kept``: transient, or equal to a file that is migrated, with the reason.

Nothing is written unless every file has a rule and, when a listing is given, the
directory is what the listing says it is. A list kept as a base and its differences is
rebuilt through the reader handed in, the old code's own, and checked against the
SHA-256 the old log recorded for it. The old directory is only read. Running the
migration again, or over a second copy of the same files, writes nothing twice.
"""

import gzip
import json
import re
from collections.abc import Callable, Iterator, Mapping
from dataclasses import dataclass, field
from datetime import UTC, datetime, timedelta
from pathlib import Path
from typing import Any, Protocol

from riffle.captures import places
from riffle.captures.log import Attempt
from riffle.captures.writing import MIGRATION, Writer
from riffle.common import files, hashing, times
from riffle.common.files import Layout
from riffle.sources.contract import Outcome, Stamp

MIGRATED, ATTEMPTS, STATE, ARCHIVED, NOT_KEPT = (
    "migrated",
    "attempts",
    "state",
    "archived only",
    "not kept",
)
CARRIED = "migrated"
SHARED = "_migrated"
"""The folder under ``state/`` for an old state file that belongs to no one source."""

_STAMP = r"\d{4}-\d\d-\d\dT\d{6}(?:\.\d+)?Z"
_DAY = r"\d{4}-\d\d-\d\d"
_RUN = rf"{_STAMP}/(?P<stamp>{_STAMP})\.(?:json|diff)\.zst"
_IN_NAME = re.compile(_STAMP)
_DAY_IN_NAME = re.compile(_DAY)
_LISTED = re.compile(r"^\\?([0-9a-f]{64}) [ *](.+)$")

# The old logs' words for what a check came to, as the outcome each is closest to.
OUTCOMES = {
    "kept": Outcome.LIST,
    "new": Outcome.LIST,
    "whole": Outcome.LIST,
    "same": Outcome.UNCHANGED,
    "unchanged": Outcome.UNCHANGED,
    "known": Outcome.UNCHANGED,
    "empty": Outcome.EMPTY,
    "missing": Outcome.EMPTY,
    "failed": Outcome.TRANSPORT,
    "error": Outcome.TRANSPORT,
    "short": Outcome.PARTIAL,
    "throttled": Outcome.THROTTLED,
}
OTHER = Outcome.NOT_MODIFIED
"""What any other word is written as: the source was asked and nothing was kept."""


class Reader(Protocol):
    """The old code's reader of stamps and of lists kept as a base and differences."""

    def parse(self, stamp: str) -> datetime | None:
        """Read a stamp the old code wrote; None when it is not one."""

    def rebuild(self, path: Path) -> bytes:
        """Return a list the old code kept as a base and differences, whole again."""


@dataclass
class Row:
    """What the migration did with the files of one rule."""

    rule: str
    fate: str
    why: str = ""
    files: int = 0
    bytes: int = 0
    sha256: str = ""
    """The SHA-256 of its files' SHA-256s and paths, a line each, in path order."""
    records: int = 0
    attempts: int = 0
    carried: int = 0


@dataclass(frozen=True)
class Listing:
    """How the old directory differs from a listing of it."""

    files: int
    missing: tuple[str, ...]
    extra: tuple[str, ...]
    changed: tuple[str, ...]

    @property
    def same(self) -> bool:
        """Say whether the directory is as listed."""
        return not (self.missing or self.extra or self.changed)


@dataclass(frozen=True)
class Migrated:
    """What a migration came to."""

    files: int
    rows: tuple[Row, ...]
    unmatched: tuple[str, ...]
    """Files no rule names; while there are any, nothing is written."""
    listing: Listing | None
    problems: tuple[str, ...]
    """Files that could not be migrated as their rule says, each with the reason."""
    written: bool

    @property
    def ok(self) -> bool:
        """Say whether each file had a rule, the listing matched, and nothing failed."""
        return self.written and not self.problems


@dataclass
class _Old:
    """The old directory as the rules see it."""

    root: Path
    reader: Reader
    present: frozenset[str]
    recorded: dict[str, dict[str, Any]] = field(default_factory=dict)
    """What the old logs recorded for a kept file, by its path."""
    problems: list[str] = field(default_factory=list)
    digests: dict[str, str] = field(default_factory=dict)

    def sha256(self, rel: str) -> str:
        if rel not in self.digests:
            self.digests[rel] = hashing.sha256(self.root / rel)
        return self.digests[rel]

    def time(self, text: object) -> datetime | None:
        """Read a time as the old code wrote one, in a stamp or in ISO 8601."""
        try:
            return self.reader.parse(str(text)) or times.parse(str(text))
        except ValueError:
            return None

    def dated(self, rel: str) -> tuple[Stamp, bool]:
        """Return when a file is from, and whether its name said so.

        When its name does not say, it is the file's own time.
        """
        named = _IN_NAME.search(rel)
        at = self.reader.parse(named.group()) if named else None
        if at is not None:
            return Stamp(at, "the time in its name"), True
        day = _DAY_IN_NAME.search(rel)
        if day:
            return Stamp(
                datetime.fromisoformat(day.group()).replace(tzinfo=UTC),
                "the day in its name",
            ), True
        changed = datetime.fromtimestamp((self.root / rel).stat().st_mtime, UTC)
        return Stamp(changed, "the file's modified time"), False

    def lines(self, rel: str) -> Iterator[dict[str, Any]]:
        """Read a log a line at a time; skip and report what is not a JSON object."""
        text = (self.root / rel).read_text(encoding="utf-8", errors="replace")
        for number, line in enumerate(text.splitlines(), 1):
            if line.strip():
                try:
                    entry = json.loads(line)
                except ValueError:
                    entry = None
                if isinstance(entry, dict):
                    yield entry
                else:
                    self.problems.append(f"{rel}: line {number} is not a log entry")


@dataclass(frozen=True)
class _Work:
    """One thing to write for one file, once its source's writer is open."""

    source: str
    store: str
    at: datetime
    write: Callable[[Writer], tuple[int, int]]
    """Write it, and return how many records and attempt lines were written now."""


@dataclass(frozen=True)
class _Done:
    """What a rule makes of one file: its fate, the reason, and the work to do."""

    fate: str
    why: str = ""
    work: tuple[_Work, ...] = ()
    carry: tuple[str, ...] = ()
    """Where under ``state/`` the file is copied to, as path parts."""


Make = Callable[[_Old, "re.Match[str]", str], _Done]


def _urn(rel: str) -> str:
    return f"urn:riffle:migrated:{rel}"


def _record(
    old: _Old,
    rel: str,
    source: str,
    feed: str,
    what: str = "",
    store: str = places.PUBLIC,
    url: str = "",
    body: Callable[[], bytes] | None = None,
    stamp: Stamp | None = None,
    at: datetime | None = None,
) -> _Work:
    """Plan one record.

    It is the bytes as served when ``what`` is empty, else a conversion that says what.
    """
    given, named = old.dated(rel) if stamp is None else (stamp, True)
    load = body or (old.root / rel).read_bytes

    def write(writer: Writer) -> tuple[int, int]:
        data = load()
        sha256 = hashing.sha256(data)
        # A file dated only by its own time is the same file wherever its bytes are the
        # same.
        if not named and any(
            kept.sha256 == sha256 for kept in writer.index.captures([feed])
        ):
            return 0, 0
        when = at or given.at
        if what:
            done = writer.conversion(feed, url or _urn(rel), data, given, when, what)
        else:
            done = writer.resource(
                feed, url or _urn(rel), data, given, when, note=f"migrated from {rel}"
            )
        return int(done.fresh), 0

    return _Work(source, store, at or given.at, write)


def _attempt(source: str, store: str, attempt: Attempt) -> _Work:
    return _Work(
        source, store, attempt.started, lambda writer: (0, int(writer.attempt(attempt)))
    )


def _said(entry: Mapping[str, Any]) -> str:
    """Return an old log entry's own word for what came.

    Without one, return the word its other keys amount to.
    """
    marks = {"same_as": "same", "kept": "kept", "not_kept": "short", "bad": "short"}
    told = entry.get("result") or entry.get("verdict")
    return str(told or next((word for key, word in marks.items() if key in entry), ""))


def _line(
    old: _Old,
    rel: str,
    source: str,
    feed: str,
    entry: Mapping[str, Any],
    at: datetime,
    store: str = places.PUBLIC,
) -> _Work:
    """Plan the attempt line of one old log entry."""
    said = _said(entry)
    why = entry.get("why") or entry.get("note") or ""
    took = timedelta(milliseconds=int(entry.get("ms") or 0))
    size = entry.get("size", entry.get("bytes"))
    detail = f"from {rel}, which said {said or 'nothing of the result'}" + (
        f": {why}" if why else ""
    )
    attempt = Attempt(
        source,
        feed,
        at,
        at + took,
        OUTCOMES.get(said, OTHER).value,
        MIGRATION,
        status=entry.get("status") if isinstance(entry.get("status"), int) else None,
        bytes=size if isinstance(size, int) else None,
        sha256=entry.get("sha256") if isinstance(entry.get("sha256"), str) else None,
        url=str(entry.get("url") or ""),
        detail=detail + "; what the earlier log never recorded is left empty",
    )
    return _attempt(source, store, attempt)


def _served(
    feed: str,
    source: str = "{store}",
    store: str = places.PUBLIC,
    url: Callable[..., str] | None = None,
) -> Make:
    """Make a rule's files resource records: bytes as served, or as handed over."""

    def make(old: _Old, found: re.Match[str], rel: str) -> _Done:
        names = found.groupdict()
        where = url(**names) if url else ""
        return _Done(
            MIGRATED,
            work=(
                _record(
                    old,
                    rel,
                    source.format(**names),
                    feed.format(**names),
                    "",
                    store,
                    where,
                ),
            ),
        )

    return make


def _converted(
    feed: str, what: str, source: str = "{store}", store: str = places.PUBLIC
) -> Make:
    """Make a rule's files conversion records: not as served, and the only copy left."""

    def make(old: _Old, found: re.Match[str], rel: str) -> _Done:
        names = found.groupdict()
        return _Done(
            MIGRATED,
            work=(
                _record(
                    old, rel, source.format(**names), feed.format(**names), what, store
                ),
            ),
        )

    return make


def _list(feed: str, what: str) -> Make:
    """Make a rule's files conversions: lists rebuilt from a base and differences."""

    def make(old: _Old, found: re.Match[str], rel: str) -> _Done:
        names = found.groupdict()
        made = old.reader.parse(names["stamp"])
        entry = old.recorded.get(rel, {})
        if made is None:
            old.problems.append(f"{rel}: its name is not a stamp")
            return _Done(MIGRATED)

        def body() -> bytes:
            data = old.reader.rebuild(old.root / rel)
            recorded = entry.get("sha256")
            if recorded and hashing.sha256(data) != recorded:
                raise ValueError(
                    "rebuilt, it is not the list the earlier log recorded (sha256 "
                    f"{recorded})"
                )
            return data

        whole = f"{what}; rebuilt from the base-and-difference store"
        work = _record(
            old,
            rel,
            names["store"],
            feed.format(**names),
            whole
            if entry.get("sha256")
            else f"{whole}; the earlier log recorded no SHA-256 to check it against",
            body=body,
            stamp=Stamp(made, "the list's own time"),
            at=old.time(entry.get("at")),
        )
        return _Done(MIGRATED, work=(work,))

    return make


def _log(
    feed: Callable[[Mapping[str, Any]], str],
    source: str = "{store}",
    store: str = places.PUBLIC,
) -> Make:
    """Make a rule's files attempt lines: one per dated entry of an old log."""

    def make(old: _Old, found: re.Match[str], rel: str) -> _Done:
        name = source.format(**found.groupdict())
        work = []
        for entry in old.lines(rel):
            at = old.time(
                entry.get("at") or entry.get("checked") or entry.get("fetched")
            )
            if at is None:
                old.problems.append(f"{rel}: an entry does not say when it was")
            else:
                work.append(_line(old, rel, name, feed(entry), entry, at, store))
        return _Done(ATTEMPTS, work=tuple(work))

    return make


def _note(source: str, feed: str, outcome: Outcome, said: str) -> Make:
    """Make a rule's files one attempt line each.

    Each such file is itself the record of an asking.
    """

    def make(old: _Old, found: re.Match[str], rel: str) -> _Done:
        names = found.groupdict()
        stamp, _named = old.dated(rel)
        text = (old.root / rel).read_text(encoding="utf-8", errors="replace").strip()
        detail = f"from {rel}: {said}" + (
            f": {' '.join(text.split())[:500]}" if text else ""
        )
        attempt = Attempt(
            source.format(**names),
            feed.format(**names),
            stamp.at,
            stamp.at,
            outcome.value,
            MIGRATION,
            detail=detail,
        )
        return _Done(ATTEMPTS, work=(_attempt(attempt.source, places.PUBLIC, attempt),))

    return make


def _state(source: str = "{store}") -> Make:
    """Make a rule's files state carried over as it is."""

    def make(old: _Old, found: re.Match[str], rel: str) -> _Done:
        name = source.format(**found.groupdict())
        return _Done(
            STATE,
            carry=(name, CARRIED, Path(rel).name) if name else (SHARED, Path(rel).name),
        )

    return make


def _left(fate: str, why: str) -> Make:
    return lambda old, found, rel: _Done(fate, why)


def _twin(old: _Old, found: re.Match[str], rel: str) -> _Done:
    """Leave a base's second copy behind, once seen to be the first copy's bytes."""
    first = rel.removesuffix(".copy.json.zst") + ".json.zst"
    if first not in old.present or old.sha256(first) != old.sha256(rel):
        old.problems.append(
            f"{rel}: it is not the bytes of the base it is the second copy of"
        )
    return _Done(
        NOT_KEPT, "the second copy of a base that is migrated, equal to it by digest"
    )


def _equal_or(make: Make, among: str, why: str) -> Make:
    """Leave a file behind when its bytes match a file's under a migrated folder."""

    def decided(old: _Old, found: re.Match[str], rel: str) -> _Done:
        others = [
            path for path in old.present if path.startswith(among) and path != rel
        ]
        if any(old.sha256(path) == old.sha256(rel) for path in others):
            return _Done(NOT_KEPT, why)
        return make(old, found, rel)

    return decided


def _extract(old: _Old, found: re.Match[str], rel: str) -> _Done:
    """Migrate a day's price extract only if the bulk file it came from is not kept."""
    day = found["day"]
    if any(
        path.startswith(f"scryfall/bulk/default_cards/{day}") for path in old.present
    ):
        return _Done(ARCHIVED, "derivable from a bulk file that is migrated")
    what = (
        "the earlier collector's extract of a day's prices from that day's first bulk "
        "file, which is not kept"
    )
    return _Done(
        MIGRATED, work=(_record(old, rel, "scryfall", "prices-extract", what),)
    )


def _checksum(old: _Old, found: re.Match[str], rel: str) -> _Done:
    """Check a recorded SHA-256 against its export; the record carries the digest."""
    export = rel.removesuffix(".sha256") + ".csv"
    said = (old.root / rel).read_text(encoding="utf-8", errors="replace").split()
    if export not in old.present or not said or said[0] != old.sha256(export):
        old.problems.append(f"{rel}: it is not the SHA-256 of the export beside it")
    return _Done(NOT_KEPT, "checked against its export; the record carries the digest")


def _event(old: _Old, found: re.Match[str], rel: str) -> _Done:
    """Migrate a parsed event only if the page data it was parsed from is not kept."""
    slug = found["slug"]
    if f"mtgo/raw/{slug}.json.gz" in old.present:
        return _Done(ARCHIVED, "parsed from a page whose data is migrated")
    what = (
        "the earlier collector's parsed event, merged by card name, so printings are "
        "gone; the page it was parsed from is not kept, and is owed again"
    )
    work = _record(old, rel, "mtgo", f"events-parsed/{slug}", what, places.PRIVATE)
    return _Done(MIGRATED, work=(work,))


def _fetched(old: _Old, slug: str) -> tuple[datetime | None, str]:
    """Return when an MTGO page was fetched and from where.

    Both come from the data object kept beside it.
    """
    try:
        with gzip.open(
            old.root / f"mtgo/raw/{slug}.json.gz", "rt", encoding="utf-8"
        ) as f:
            kept = json.load(f)
        return old.time(kept.get("fetched")), str(kept.get("url") or "")
    except (OSError, ValueError, EOFError, AttributeError):
        return None, ""


def _page(old: _Old, found: re.Match[str], rel: str) -> _Done:
    """Migrate a page's data object, dated by the fetch time kept inside it."""
    fetched, _url = _fetched(old, found["slug"])
    if fetched is None:
        old.problems.append(f"{rel}: it does not say when its page was fetched")
        return _Done(MIGRATED)
    what = (
        "the page's data object, pulled out by a regular expression and wrapped by "
        "the earlier collector"
    )
    stamp = Stamp(fetched, "fetched")
    work = _record(
        old, rel, "mtgo", f"events/{found['slug']}", what, places.PRIVATE, stamp=stamp
    )
    return _Done(MIGRATED, work=(work,))


def _page_as_served(old: _Old, found: re.Match[str], rel: str) -> _Done:
    """Migrate an mtgo.com page as served, unpacked, dated by the data object beside it.

    A page kept without its data object, as a run cut off between the two leaves one, is
    dated by the file's own time.
    """
    fetched, url = _fetched(old, found["slug"])
    stamp = None if fetched is None else Stamp(fetched, "fetched")

    def served() -> bytes:
        return gzip.decompress((old.root / rel).read_bytes())

    work = _record(
        old,
        rel,
        "mtgo",
        f"pages/{found['slug']}",
        "",
        places.PRIVATE,
        url,
        served,
        stamp,
    )
    return _Done(MIGRATED, work=(work,))


def _bulk_url(type: str, stamp: str, **_more: str) -> str:
    kind = type.replace("_", "-")
    return (
        f"https://data.scryfall.io/{kind}/{kind}-"
        f"{re.sub(r'[^0-9]', '', stamp)[:14]}.jsonl.gz"
    )


def _by(
    key: str, default: str = "", prefix: str = ""
) -> Callable[[Mapping[str, Any]], str]:
    return lambda entry: prefix + str(entry.get(key) or default)


@dataclass(frozen=True)
class Rule:
    """One row of the inventory: the files it names and what becomes of them."""

    name: str
    pattern: str
    make: Make


_STORES = "(?P<store>cardkingdom|manapool|cardmarket|tcgcsv|mtgjson|goatbots|scryfall)"
_COMPOSITE = "the earlier collector's composite of parsed responses, one line per set"
_DECODED = "the body after gzip decoding; the served bytes were not kept"
_HISTORY = _left(ARCHIVED, "operations history")
RULES: tuple[Rule, ...] = (
    Rule(
        "locks and files mid-write",
        r"(.*/)?[^/]+\.(lock|new)",
        _left(NOT_KEPT, "transient by definition"),
    ),
    Rule(
        "damaged base copies",
        r".*\.json\.zst\.damaged-[^/]+",
        _left(ARCHIVED, "replaced from its twin"),
    ),
    Rule(
        "damaged collector state",
        r".*\.damaged-[^/]+",
        _left(
            ARCHIVED,
            "set aside under a dated name when it could not be read, and its state "
            "started fresh",
        ),
    ),
    Rule("second copies of bases", rf".*/{_STAMP}/{_STAMP}\.copy\.json\.zst", _twin),
    Rule(
        "files set aside",
        rf"{_STORES}/aside/(?P<name>[^/]+?)(-{_STAMP}.*)?",
        _served("aside/{name}"),
    ),
    Rule(
        "Scryfall bulk files set aside",
        r"(?P<store>scryfall)/bulk/(?P<type>[^/]+)/[^/]+\.bad",
        _served("aside/bulk/{type}"),
    ),
    Rule(
        "Scryfall bulk files",
        rf"(?P<store>scryfall)/bulk/(?P<type>[^/]+)/(?P<stamp>{_STAMP})\.jsonl?(\.gz)?",
        _served("bulk/{type}", url=_bulk_url),
    ),
    Rule(
        "Scryfall bulk checks",
        r"(?P<store>scryfall)/bulk/checks\.jsonl",
        _log(_by("type", "unknown", "bulk/")),
    ),
    Rule(
        "Scryfall set lists",
        rf"(?P<store>scryfall)/sets/{_STAMP}\.json",
        _served("sets"),
    ),
    Rule(
        "Scryfall set checks",
        r"(?P<store>scryfall)/sets/checks\.jsonl",
        _log(lambda entry: "sets"),
    ),
    Rule(
        "the newest Scryfall set list's copy",
        r"(?P<store>scryfall)/sets\.json",
        _equal_or(
            _served("sets"),
            "scryfall/sets/",
            "equal by digest to a set list that is migrated",
        ),
    ),
    Rule(
        "Scryfall price extracts",
        rf"scryfall/daily/(?P<day>{_DAY})\.jsonl\.gz",
        _extract,
    ),
    Rule(
        "the one bulk file kept before bulk files were kept by time",
        r"default-cards\.jsonl?(\.gz)?",
        _served("bulk/default_cards", source="scryfall"),
    ),
    Rule(
        "that bulk file's publish time",
        r"bulk-meta\.json",
        _note(
            "scryfall",
            "bulk/default_cards",
            Outcome.LIST,
            "the publish time of the one bulk file kept then",
        ),
    ),
    Rule(
        "watch logs",
        rf"{_STORES}/(watch/\d{{4}}-\d\d|watch)\.jsonl",
        _log(_by("list", "unknown")),
    ),
    Rule(
        "watch log summaries",
        rf"{_STORES}/watch/\d{{4}}-\d\d\.summary\.json",
        _left(NOT_KEPT, "derivable from the log"),
    ),
    Rule("ETags", rf"{_STORES}/watch-etags\.json", _state()),
    Rule(
        "TCGCSV price lists",
        rf"(?P<store>tcgcsv)/lists/(?P<game>[^/]+)/{_RUN}",
        _list("{game}/prices", _COMPOSITE),
    ),
    Rule(
        "TCGCSV product lists",
        rf"(?P<store>tcgcsv)/products/(?P<game>[^/]+)/{_RUN}",
        _list("{game}/products", _COMPOSITE),
    ),
    Rule(
        "TCGCSV daily composites",
        rf"(?P<store>tcgcsv)/daily/{_DAY}/(?P<game>[^/]+)/prices\.jsonl\.gz",
        _converted("{game}/prices", _COMPOSITE),
    ),
    Rule(
        "TCGCSV days left unfinished",
        rf"(?P<store>tcgcsv)/daily/{_DAY}/(?P<game>[^/]+)/(?P<name>[^/]+)\.jsonl\.part",
        _converted(
            "{game}/{name}/unfinished",
            f"{_COMPOSITE}, from a day left unfinished, so it is not whole",
        ),
    ),
    Rule(
        "TCGCSV responses",
        rf"(?P<store>tcgcsv)/daily/{_DAY}/(?P<name>last-updated)\.txt",
        _served("{name}"),
    ),
    Rule(
        "TCGCSV categories",
        rf"(?P<store>tcgcsv)/daily/{_DAY}/(?P<name>categories)\.json",
        _served("{name}"),
    ),
    Rule(
        "TCGCSV groups",
        rf"(?P<store>tcgcsv)/daily/{_DAY}/(?P<game>[^/]+)/groups\.json",
        _served("{game}/groups"),
    ),
    Rule(
        "TCGCSV finished days of prices",
        rf"(?P<store>tcgcsv)/daily/{_DAY}/(?P<game>[^/]+)/kept\.json",
        _note("tcgcsv", "{game}/prices", Outcome.LIST, "a finished day's log entry"),
    ),
    Rule(
        "TCGCSV finished days of products",
        rf"(?P<store>tcgcsv)/daily/{_DAY}/(?P<game>[^/]+)/products\.json",
        _note("tcgcsv", "{game}/products", Outcome.LIST, "a finished day's log entry"),
    ),
    Rule(
        "TCGCSV sets never fetched",
        rf"(?P<store>tcgcsv)/daily/{_DAY}/(?P<game>[^/]+)/missing\.txt",
        _note("tcgcsv", "{game}/prices", Outcome.PARTIAL, "the sets never fetched"),
    ),
    Rule("the TCGCSV request count", r"(?P<store>tcgcsv)/requests\.json", _state()),
    Rule(
        "price lists",
        rf"(?P<store>cardkingdom|manapool)/lists/(?P<list>[^/]+)/{_RUN}",
        _list("{list}", _DECODED),
    ),
    Rule(
        "price lists kept a day at a time",
        rf"(?P<store>cardkingdom|manapool)/daily/{_DAY}/(?P<list>[^/]+?)\.json\.gz",
        _converted(
            "{list}",
            f"{_DECODED}; one list a day, packed again by the earlier collector",
        ),
    ),
    Rule(
        "Cardmarket guides",
        rf"(?P<store>cardmarket)/lists/(?P<game>[^/]+)/{_RUN}",
        _list("{game}/guide", _DECODED),
    ),
    Rule(
        "Cardmarket product lists",
        rf"(?P<store>cardmarket)/products/(?P<game>[^/]+)/(?P<kind>[^/]+)/{_RUN}",
        _list("{game}/products/{kind}", _DECODED),
    ),
    Rule(
        "Cardmarket guides kept a day at a time",
        r"(?P<store>cardmarket)/daily/[^/]+/(?P<game>[^/]+)\.json\.gz",
        _converted(
            "{game}/guide",
            f"{_DECODED}; one guide a day, packed again by the earlier collector",
        ),
    ),
    Rule("Cardmarket's games", r"(?P<store>cardmarket)/games\.json", _state()),
    Rule(
        "GoatBots lists",
        rf"(?P<store>goatbots)/lists/(?P<list>prices|cards)/{_RUN}",
        _list(
            "{list}/extracted",
            "extracted from the zip whose digest the watch log records",
        ),
    ),
    Rule(
        "GoatBots daily zips",
        rf"(?P<store>goatbots)/daily/{_DAY}\.zip",
        _served("prices/daily"),
    ),
    Rule(
        "GoatBots card definitions",
        r"(?P<store>goatbots)/card-definitions\.zip",
        _served("cards"),
    ),
    Rule(
        "GoatBots yearly zips",
        r"(?P<store>goatbots)/yearly/\d{4}(-partial|-short-[^/]+)?\.zip",
        _served("prices/yearly"),
    ),
    Rule(
        "years GoatBots had no archive for",
        r"(?P<store>goatbots)/yearly/\d{4}\.none",
        _note(
            "goatbots",
            "prices/yearly",
            Outcome.EMPTY,
            "the source said it had no archive for the year",
        ),
    ),
    Rule(
        "MTGJSON lists",
        rf"(?P<store>mtgjson)/lists/(?P<list>[^/]+)/{_RUN}",
        _list(
            "{list}", "decompressed from the xz file whose digest the watch log records"
        ),
    ),
    Rule(
        "MTGJSON daily prices",
        rf"(?P<store>mtgjson)/daily/{_DAY}\.json\.xz",
        _served("prices-today"),
    ),
    Rule(
        "MTGJSON ninety days of prices",
        rf"(?P<store>mtgjson)/90-days/{_DAY}\.json\.xz",
        _served("all-prices"),
    ),
    Rule("MTGO pages' data", r"mtgo/raw/(?P<slug>[^/]+)\.json\.gz", _page),
    Rule(
        "MTGO pages as served", r"mtgo/raw/(?P<slug>[^/]+)\.html\.gz", _page_as_served
    ),
    Rule("MTGO parsed events", r"mtgo/(\d{4}/\d\d/)?(?P<slug>[^/]+)\.json", _event),
    Rule(
        "MTGO parsed events kept twice",
        r"mtgo/.*\.json\.dup",
        _left(ARCHIVED, "a second copy of a parsed event"),
    ),
    Rule(
        "the MTGO queue's state",
        r"mtgo-(owed|months|ages|pace|misses|robots)\.json|mtgo-owed-set-aside\.jsonl",
        _state("mtgo"),
    ),
    Rule(
        "the MTGO request log",
        r"mtgo-requests\.jsonl",
        _log(lambda entry: "requests", "mtgo", places.PRIVATE),
    ),
    Rule(
        "ManaBox exports",
        rf"manabox/{_STAMP}\.csv",
        _served("collection", "manabox", places.OWNER),
    ),
    Rule("ManaBox exports' recorded digests", rf"manabox/{_STAMP}\.sha256", _checksum),
    Rule(
        "the collection in use",
        r"collection\.csv",
        _equal_or(
            _served("collection", "manabox", places.OWNER),
            "manabox/",
            "equal by digest to an export that is migrated",
        ),
    ),
    Rule(
        "the Arena collection",
        r"arena-collection\.txt",
        _served("collection", "arena", places.OWNER),
    ),
    Rule("empty-answer counts", r"empty-answers\.json", _state("")),
    Rule("pauses the sources asked for", r"not-before/[^/]+", _state("")),
    Rule(
        "the preconstructed boxes cache",
        r"precons\.json",
        _left(ARCHIVED, "derivable from a source that is migrated"),
    ),
    Rule(
        "database dumps",
        r"db-backups/.*",
        _left(ARCHIVED, "dumps of the earlier catalog"),
    ),
    Rule(
        "copies of generated notes",
        r"notes-backup/.*",
        _left(ARCHIVED, "copies made before notes were rewritten"),
    ),
    Rule(
        "operations history",
        r"disk\.jsonl|sync-state(\..*)?\.json|[^/]+\.log|failing/.*|runs/.*",
        _HISTORY,
    ),
)


def _recorded(old: _Old) -> None:
    """Gather each kept file's fetch time and SHA-256, as the old logs recorded them."""
    for rel in sorted(old.present):
        logged = re.fullmatch(rf"{_STORES}/(watch/\d{{4}}-\d\d|watch)\.jsonl", rel)
        finished = re.fullmatch(
            rf"tcgcsv/daily/{_DAY}/[^/]+/(kept|products)\.json", rel
        )
        if logged:
            for entry in old.lines(rel):
                if isinstance(entry.get("file"), str):
                    old.recorded[entry["file"]] = entry
        elif finished:
            entry = files.read_json(old.root / rel, {})
            if isinstance(entry, dict) and isinstance(entry.get("file"), str):
                old.recorded.setdefault(entry["file"], entry)
    # The logs were read here for what they record; a damaged line is reported when its
    # log is migrated.
    old.problems.clear()


def check(old: Path, listing: Path) -> Listing:
    """Compare a directory with a listing of it, as ``sha256sum`` writes one.

    The listing has a SHA-256 and a path to a line.

    Raises:
        ValueError: A line of the listing is not a digest and a path.
    """
    listed = {}
    for number, line in enumerate(listing.read_text(encoding="utf-8").splitlines(), 1):
        if line.strip():
            found = _LISTED.match(line)
            if not found:
                raise ValueError(
                    f"{listing}: line {number} is not a SHA-256 and a path"
                )
            listed[found[2].removeprefix("./")] = found[1]
    present = {
        path.relative_to(old).as_posix() for path in old.rglob("*") if path.is_file()
    }
    shared = sorted(present & listed.keys())
    return Listing(
        len(listed),
        tuple(sorted(listed.keys() - present)),
        tuple(sorted(present - listed.keys())),
        tuple(path for path in shared if hashing.sha256(old / path) != listed[path]),
    )


def migrate(
    old: Path, reader: Reader, *, root: Path | None = None, listing: Path | None = None
) -> Migrated:
    """Bring an old data directory into the store, and say what became of every file.

    Args:
        old: The old data directory. It is only read.
        reader: The old code's reader of its stamps and of its base-and-difference
            lists.
        root: The data directory of the store; the one in use when not given.
        listing: A listing of the old directory to check it against first.

    Raises:
        ValueError: The listing cannot be read.
        Locked: Another run is writing one of the sources.
    """
    present = frozenset(
        path.relative_to(old).as_posix() for path in old.rglob("*") if path.is_file()
    )
    seen = _Old(old, reader, present)
    compared = check(old, listing) if listing is not None else None
    rules = [(rule, re.compile(rule.pattern)) for rule in RULES]
    matched = []
    unmatched = []
    for rel in sorted(present):
        named = next(
            (
                (rule, found)
                for rule, pattern in rules
                if (found := pattern.fullmatch(rel))
            ),
            None,
        )
        if named is None:
            unmatched.append(rel)
        else:
            matched.append((rel, *named))
    if unmatched or (compared is not None and not compared.same):
        return Migrated(len(present), (), tuple(unmatched), compared, (), False)

    _recorded(seen)
    held = files.layout(root)
    rows: dict[tuple[str, str, str], Row] = {}
    lines: dict[tuple[str, str, str], list[str]] = {}
    work: list[tuple[_Work, Row, str]] = []
    for rel, rule, names in matched:
        done = rule.make(seen, names, rel)
        key = (rule.name, done.fate, done.why)
        row = rows.setdefault(key, Row(*key))
        row.files += 1
        row.bytes += (old / rel).stat().st_size
        lines.setdefault(key, []).append(f"{seen.sha256(rel)}  {rel}\n")
        work += [(each, row, rel) for each in done.work]
        if done.carry:
            target = held.root.joinpath("state", *done.carry)
            if not target.exists() or hashing.sha256(target) != seen.sha256(rel):
                files.atomic_write(target, (old / rel).read_bytes())
                row.carried += 1
    for key, row in rows.items():
        row.sha256 = hashing.sha256("".join(lines[key]).encode())

    _write(held, work, seen)
    ordered = tuple(sorted(rows.values(), key=lambda row: (row.rule, row.fate)))
    return Migrated(len(present), ordered, (), compared, tuple(seen.problems), True)


def _write(held: Layout, work: list[tuple[_Work, Row, str]], seen: _Old) -> None:
    """Write every planned record, one writer a source at a time, oldest first.

    Each capture then follows the ones before it. A file the old reader cannot read is a
    problem named, and the rest are written all the same.
    """
    for source, store in sorted(
        {(each.source, each.store) for each, _row, _rel in work}
    ):
        mine = [
            item for item in work if (item[0].source, item[0].store) == (source, store)
        ]
        with Writer(held, source, store, MIGRATION, replay=True) as writer:
            for each, row, rel in sorted(mine, key=lambda item: item[0].at):
                try:
                    records, attempts = each.write(writer)
                # The reader is the old code's, and what it raises on a damaged file is
                # its own.
                except Exception as e:  # noqa: BLE001
                    seen.problems.append(f"{rel}: {e}")
                else:
                    row.records += records
                    row.attempts += attempts
