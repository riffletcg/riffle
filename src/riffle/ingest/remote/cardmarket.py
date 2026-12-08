"""Keep every price guide Cardmarket publishes, in euros.

There is one for every game it sells and for its accessories.

Cardmarket, Europe's card marketplace, publishes a price guide per game, most days once
(on 2026-09-30 a second came 7 hours after the first), every guide within a minute of
the others (02:44 to 02:48 Central European Time on the first days kept), on its public
download server, as plain JSON, no key needed:

    https://downloads.s3.cardmarket.com/productCatalog/priceGuide/price_guide_<id>.json

<id> is Cardmarket's game ID (1 is Magic, 16 Flesh and Blood, 18 One Piece), or
accessories for sleeves, binders, and the rest, which belong to no game. A price guide
is

    {"version": 1, "createdAt": "2026-09-27T02:45:12+0200",
     "priceGuides": [{"idProduct", "idCategory", "avg", "low", "trend", "avg1", "avg7",
                      "avg30", "avg-foil", "low-foil", ...}]}

one row per product, sealed ones included, prices in EUR or null ("-holo" instead of
"-foil" for Pokémon). A Magic single's idProduct is Scryfall's cardmarket_id; every
other product, Magic's sealed ones included, is named in Cardmarket's product lists
(productCatalog/productList/products_singles_<id>.json and products_nonsingles_<id>.json
on the same server), which the loader reads. Riffle keeps every guide and every product
list as returned, by the run rule (riffle.runs): a run's first whole, twice, and each
later one as a difference against it, under its createdAt in UTC:

    <data_dir>/cardmarket/lists/<game>/<base's stamp>/...
        the guides
    <data_dir>/cardmarket/products/<game>/<singles|nonsingles>/<run>/...
        the product lists

The product lists are made hours after the guides (11:27 UTC against 00:52 on
2026-09-29), so each is a list of its own, asked when its own next is due. One that
isn't whole JSON is set aside once a publish. One Cardmarket has never served
(accessories' answer 403) is asked for again once a Cardmarket day, at the look, so it's
kept from the day it first answers.

<game> is mtg, fab, or op for the games played and the name as a slug (pokemon) for the
rest. Every game's guide is kept, played or not, the games Cardmarket adds too: once a
Cardmarket day (the first run after a guide made since the last look) a run looks for
new games, asking for the guide of every game ID not known, from 1 to PAST past the
highest known, by its first bytes. Each ID whose guide answers is a game, named from the
first categoryName in its singles product list (products_singles_<id>.json: "Cyberpunk
Single" is cyberpunk) and asked for from then on like the rest; with no name there, it's
game-<id>. The games learned, and when a run last looked:

    <data_dir>/cardmarket/games.json
        {"version": 1, "data": {"looked": <UTC>, "games":
         {"cyberpunk": {"id": 23, "category": "Cyberpunk Single", "found": <UTC>}}}}

A look that fails isn't recorded, so the next run looks again; a games.json that can't
be read is set aside (riffle.watch.watching.state), and its games are learned again at
once.

`riffle watch cardmarket` asks for a game's guide when riffle.watch.cadence says its
next is due, learned from its own createdAt times and checks (at every firing until it
has 14 gaps), carrying the ETag of the guide last kept: a guide not new costs a 304 and
no body. One that answers under a new ETag with its createdAt kept is read whole and
compared with the one kept before the ETag is taken (riffle.watch.watching.again). Its
product lists likewise. Each list asked for is a step of its own; the lists not due
share one line. Every check goes in <data_dir>/cardmarket/watch/<month>.jsonl. Until
2026-09-29 Riffle kept one guide a day, gzipped, under the day of its createdAt; those
stay:

    <data_dir>/cardmarket/daily/<day>/<game>.json.gz

A game Cardmarket has no guide for (404, or the 403 its download server answers for a
file it has never served) fails for the games played. For the rest it's noted and asked
for again each time it's due, and after a day of it, it's a warning
(riffle.ingest.remote._empties). A 403 for a file kept before isn't "no guide":
something changed, perhaps a block, so it fails its step like any error, and a run whose
every game is refused so fails every one. A guide with no rows is kept nowhere and
handled the same way, played or not. If Cardmarket doesn't answer at all, the games
after it fail at once instead of each waiting out its own retries. Headers, retries, and
429 handling: riffle.net.
"""

import gzip
import json
import re
import time
import zlib
from collections.abc import Callable, Collection
from dataclasses import dataclass, field
from datetime import UTC, datetime
from functools import partial
from pathlib import Path
from typing import Any

from riffle import net, runs, times
from riffle.common import hashing
from riffle.common.words import count
from riffle.config import data_dir
from riffle.ingest.remote import _empties as empties
from riffle.progress import SILENT, Step, Tracker
from riffle.sources import bodies
from riffle.watch import watching

BASE = "https://downloads.s3.cardmarket.com/productCatalog/priceGuide"
PRODUCTS = "https://downloads.s3.cardmarket.com/productCatalog/productList"
STORE = "cardmarket"
# The games played, by Cardmarket game ID: fetched first, and a missing guide fails
# them.
GAMES = {"mtg": 1, "fab": 16, "op": 18}
# Every other game Cardmarket sells, and its accessories, kept too; one no longer
# published is skipped.
OTHERS: dict[str, int | str] = {
    "accessories": "accessories",
    "battle-spirits-saga": 20,
    "digimon": 17,
    "dragoborne": 11,
    "dragon-ball-super": 13,
    "final-fantasy": 9,
    "force-of-will": 7,
    "lorcana": 19,
    "my-little-pony": 12,
    "pokemon": 6,
    "riftbound": 22,
    "spoils": 5,
    "star-wars-destiny": 15,
    "star-wars-unlimited": 21,
    "vanguard": 8,
    "weiss-schwarz": 10,
    "world-of-warcraft": 2,
    "yugioh": 3,
}
# How far past the highest game ID known a look for new games asks. Not learned:
# Cardmarket has added one game at a time, in ID order (Riftbound 22, Cyberpunk 23 on
# 2026-08-27, Gundam 24 on 2026-09-01), so there's nothing to learn it from. Five leaves
# room for IDs taken before their guide goes up, each a 403 at a look.
PAST = 5
# A look's entries in the watch log.
LOOK = "new games"
# Each game's product lists: products_<kind>_<id>.json.
KINDS = ("singles", "nonsingles")
CATEGORY = re.compile(rb'"categoryName"\s*:\s*("(?:[^"\\]|\\.)*")')
# What Cardmarket's download server answers for a file it has never served: a 403, as S3
# does for a name it doesn't hold, or a 404. A 403 for a file kept before is an error
# (missing).
NEVER_SERVED = (403, 404)
GAMES_FILE = "games.json"

# net.fetch_new
Fetch = Callable[..., net.Fetched | None]


def daily_dir() -> Path:
    """Return where the guides kept once a day before 2026-09-29 are."""
    return data_dir() / STORE / "daily"


def lists_dir(game: str) -> Path:
    """Return where a game's guides are kept, by the run rule."""
    return data_dir() / STORE / "lists" / game


def products_dir(game: str, kind: str) -> Path:
    """Return where the run rule keeps a game's product lists of one kind (KINDS)."""
    return data_dir() / STORE / "products" / game / kind


def missing(kept: bool) -> tuple[int, ...]:
    """Return the statuses that mean Cardmarket has no such file.

    NEVER_SERVED, or only 404 once one is kept.
    """
    return (404,) if kept else NEVER_SERVED


def created_at(stamp: object) -> datetime:
    """Read a guide's createdAt, e.g. 2026-09-27T02:45:12+0200."""
    if not isinstance(stamp, str):
        raise ValueError(f"createdAt {stamp!r}")
    return datetime.strptime(stamp, "%Y-%m-%dT%H:%M:%S%z")


def _created(head: bytes) -> datetime | None:
    """Return when a guide's first bytes say it was made; None if they don't say.

    The createdAt is read only from the fields the file opens with, before its rows
    (riffle.sources.bodies.leading_fields), never from a row.
    """
    try:
        return created_at(bodies.leading_fields(head).get("createdAt"))
    except ValueError:
        return None


def stamp(path: Path) -> datetime | None:
    """Return when Cardmarket made a guide kept by the day; None if it can't be read.

    Guides were kept by the day before 2026-09-29.
    """
    try:
        with gzip.open(path) as f:
            return _created(f.read(256))
    except (OSError, EOFError, zlib.error):
        return None


def made(game: str) -> list[datetime]:
    """Return when Cardmarket made each guide kept for a game, in UTC, oldest first.

    Each once, though the guides of 2026-09-27 to 29 are kept in both daily/ and lists/.
    """
    found = [stamp(path) for path in daily_dir().glob(f"*/{game}.json.gz")]
    found += [runs.parse(name) for name in runs.kept(lists_dir(game))]
    return sorted({at.astimezone(UTC) for at in found if at is not None})


def games_path() -> Path:
    """Return where the games learned, and when a run last looked, are kept."""
    return data_dir() / STORE / GAMES_FILE


def _games(saved: dict[str, Any]) -> bool:
    """Say whether games.json holds the learned games: each by name, with its ID."""
    known = saved.get("games", {})
    return isinstance(known, dict) and all(
        isinstance(game, dict) and isinstance(game.get("id"), int)
        for game in known.values()
    )


def _saved(now: datetime | None) -> tuple[dict[str, Any], str]:
    """Return games.json as saved, and where it was set aside if it couldn't be read.

    See riffle.watch.watching.state.
    """
    return watching.state(STORE, GAMES_FILE, now is not None, _games)


def _save(looked: datetime, known: dict[str, dict[str, Any]]) -> None:
    watching.save_state(
        STORE, GAMES_FILE, {"looked": watching.at(looked), "games": known}
    )


def learned() -> dict[str, int]:
    """Return each game learned from Cardmarket, by name: its game ID.

    Empty while games.json can't be read.
    """
    return {name: game["id"] for name, game in _saved(None)[0].get("games", {}).items()}


def games() -> dict[str, int | str]:
    """Return every game whose guide is asked for, by name: its Cardmarket game ID.

    The games played first, then the rest by name, the ones learned among them.
    """
    rest: dict[str, int | str] = {**learned(), **OTHERS}
    return {**GAMES, **{name: rest[name] for name in sorted(rest) if name not in GAMES}}


def _ids(ids: list[int]) -> str:
    """Return game IDs to read at a glance: 4, 14, 25-29."""
    spans: list[list[int]] = []
    for ref in ids:
        if spans and ref == spans[-1][-1] + 1:
            spans[-1].append(ref)
        else:
            spans.append([ref])
    return ", ".join(str(s[0]) if len(s) == 1 else f"{s[0]}-{s[-1]}" for s in spans)


def _first(fetch: Fetch, url: str) -> net.Fetched | None:
    """Return a file's first bytes, then hang up; None if Cardmarket doesn't have it."""
    # Never written: the answer is known at once.
    probe = data_dir() / STORE / "look.new"
    return fetch(
        url, probe, lambda head: True, accept="application/json", missing=NEVER_SERVED
    )


def _name(ref: int, fetch: Fetch, taken: Collection[str]) -> tuple[str, str | None]:
    """Return a game found's name, and the category it's named from.

    The name is the first categoryName in its singles product list less " Single"
    ("Cyberpunk Single" is cyberpunk), its ID after it if a game has the name already;
    game-<id>, and no category, if the list gives none.
    """
    got = _first(fetch, f"{PRODUCTS}/products_singles_{ref}.json")
    found = CATEGORY.search(got.head) if got is not None else None
    try:
        category = json.loads(found.group(1)) if found else None
    except ValueError:
        category = None
    name = (
        watching.slug(category.removesuffix(" Single"))
        if isinstance(category, str)
        else ""
    )
    if not name:
        return f"game-{ref}", None
    return (f"{name}-{ref}" if name in taken else name), category


@dataclass
class Look:
    """What a look for new games asked, and what it found."""

    # The game IDs asked for.
    asked: list[int]
    # name -> {"id", "category", "found"}
    found: dict[str, dict[str, Any]] = field(default_factory=dict)
    # Answered with something not a guide.
    odd: list[int] = field(default_factory=list)


def _look(fetch: Fetch, known: dict[str, int | str], now: datetime) -> Look:
    """Ask for the guide of each unknown game ID, from 1 to PAST past the highest known.

    Each is asked by its first bytes; each that answers with a guide is a game found,
    and named. Any FetchError ends the look.
    """
    ids = {ref for ref in known.values() if isinstance(ref, int)}
    look = Look(
        [ref for ref in range(1, max(ids, default=0) + PAST + 1) if ref not in ids]
    )
    for ref in look.asked:
        got = _first(fetch, f"{BASE}/price_guide_{ref}.json")
        if got is not None and _created(got.head) is None:
            look.odd.append(ref)
        elif got is not None:
            name, category = _name(ref, fetch, [*known, *look.found])
            look.found[name] = {
                "id": ref,
                "category": category,
                "found": watching.at(now),
            }
    return look


def _looked(fetch: Fetch, tracker: Tracker, now: datetime) -> dict[str, int] | None:
    """Look for new games (_look) once a Cardmarket day, as its own step.

    A look is made when no run has looked yet, or a guide kept was made after the last
    look. Returns the games found, by name: their IDs, saved in games.json with the
    look's time. None when no look was made, or it failed, which saves nothing.
    """
    saved, where = _saved(now)
    damaged = f"{GAMES_FILE} couldn't be read: set aside as {where}; " if where else ""
    looked = runs.parse(str(saved.get("looked", "")))
    newest = max((at for game in games() for at in made(game)[-1:]), default=None)
    if looked is not None and (newest is None or newest <= looked):
        return None
    step = tracker.step(f"Cardmarket {LOOK}")
    entry: dict[str, Any] = {"at": watching.at(now), "list": LOOK}
    started = time.monotonic()
    try:
        look = _look(fetch, games(), now)
    except (net.FetchError, OSError) as e:
        step.warn(f"{damaged}not looked: {e}; looked again next run")
        seconds = round(time.monotonic() - started, 1)
        watching.log(
            STORE, entry | {"result": "failed", "why": str(e), "seconds": seconds}
        )
        return None
    _save(now, saved.get("games", {}) | look.found)
    names = [f"{name} ({game['id']})" for name, game in look.found.items()]
    said = [
        f"{'found ' + ', '.join(names) if names else 'no new game'}; asked "
        f"{_ids(look.asked)}"
    ]
    unnamed = [name for name, game in look.found.items() if not game["category"]]
    said += [f"{name}: no name in its product list" for name in unnamed]
    said += [
        f"game {ref} answered with something not a price guide" for ref in look.odd
    ]
    if damaged or len(said) > 1:
        step.warn(damaged + "; ".join(said))
    else:
        step.ok(said[0])
    found = {name: game["id"] for name, game in look.found.items()}
    seconds = round(time.monotonic() - started, 1)
    watching.log(
        STORE,
        entry
        | {"result": "looked", "asked": look.asked, "found": found, "seconds": seconds},
    )
    return found


@dataclass(frozen=True)
class _File:
    """A game's price guide, or one kind (KINDS) of its product lists.

    It is what _collect asks for and keeps.
    """

    game: str
    ref: int | str
    # None for the guide.
    kind: str | None
    # Its name as served, and where it's asked for.
    name: str
    url: str
    # Its name in the watch log, and the key its ETag is saved under.
    listed: str
    # Where it's kept, by the run rule, and where a fetch is written before it's kept.
    folder: Path
    fresh: Path
    # Its key in riffle.ingest.remote._empties.
    key: str
    # The field its rows are in, and what a step calls it.
    rows: str
    noun: str


def _file(game: str, ref: int | str, kind: str | None = None) -> _File:
    """Return a game's price guide, or with kind set, its product list of that kind."""
    if kind is None:
        name, folder = f"price_guide_{ref}.json", lists_dir(game)
        return _File(
            game,
            ref,
            kind,
            name,
            f"{BASE}/{name}",
            game,
            folder,
            folder.parent / f"{game}.new",
            f"{STORE}/{game}",
            "priceGuides",
            "guide",
        )
    name, folder = f"products_{kind}_{ref}.json", products_dir(game, kind)
    return _File(
        game,
        ref,
        kind,
        name,
        f"{PRODUCTS}/{name}",
        f"{game} {kind}",
        folder,
        folder.parent / f"{kind}.new",
        f"{STORE}/{game}/{kind}",
        "products",
        "product list",
    )


def _collect(
    file: _File, fetch: Fetch, tags: dict[str, str], now: datetime, step: Step
) -> dict[str, Any]:
    """Ask for a game's guide or one of its product lists once, and keep it if it's new.

    End step saying what came; return the log entry. "why" is in it when the step failed
    without an error, for a played game with no guide (_missing). A file kept is kept by
    the run rule under its createdAt (_keep).
    """
    have = runs.kept(file.folder)
    etag = tags.get(file.listed)

    def known(head: bytes) -> bool:
        # A file sent an ETag that answers 200 has changed from that ETag's: it's read
        # whole.
        at = _created(head)
        return etag is None and at is not None and runs.name(at) in have

    served_before = bool(have) or (file.kind is None and bool(made(file.game)))
    try:
        file.fresh.parent.mkdir(parents=True, exist_ok=True)
        got = _fetched(fetch, file.url, file.fresh, known, etag, step, served_before)
        if got is None:
            return _missing(file, bool(have), now, step)
        if got.status == "unchanged":
            step.ok(f"no new {file.noun} since the last one kept")
            return {"result": "unchanged"}
        if got.status == "known":
            at = _created(got.head)
            # known() found it.
            assert at is not None  # noqa: S101
            # Hung up on, so its body was never compared: its ETag isn't taken.
            step.ok(f"have the {file.noun} made {times.shown(at)}")
            return {"result": "known", "made": runs.name(at)}
        return _keep(file, got, have, tags, now, step)
    finally:
        file.fresh.unlink(missing_ok=True)


def _missing(file: _File, kept: bool, now: datetime, step: Step) -> dict[str, Any]:
    """End step for a game's file Cardmarket doesn't have, and return the log entry.

    A product list none of which is kept is one Cardmarket serves none of yet: asked for
    again once a Cardmarket day. Otherwise a played game's step fails, and the rest are
    noted.
    """
    if file.kind is not None and not kept:
        step.ok("Cardmarket serves none yet; asked again once a Cardmarket day")
        return {"result": "missing"}
    what = "" if file.kind is None else f"{file.kind} product list"
    if file.game not in GAMES:
        empties.report(step, file.key, f"no {what or 'guide'}", now)
        return {"result": "missing"}
    gone = empties.record(file.key, f"no {what or 'guide'}", now)
    since = (
        f" since {gone.first.date()} ({gone.runs} runs in a row)"
        if gone.runs > 1
        else ""
    )
    why = f"Cardmarket has no {what or 'price guide'} for game {file.ref}{since}"
    step.fail(why)
    return {"result": "missing", "why": why}


def _keep(
    file: _File,
    got: net.Fetched,
    have: dict[str, Path],
    tags: dict[str, str],
    now: datetime,
    step: Step,
) -> dict[str, Any]:
    """Keep a guide or product list fetched whole, by the run rule under its createdAt.

    End step saying what came; return the log entry. One with no rows keeps nothing. One
    made when one kept was is compared with it (riffle.watch.watching.again). Its ETag
    is taken once it's kept or compared.
    """
    body = file.fresh.read_bytes()
    rows, at = _parsed(file, body, got, now)
    if not rows:
        empties.report(step, file.key, f"empty {file.noun}", now)
        return {"result": "empty"}
    empties.clear(file.key, now)
    if runs.name(at) in have:
        said = f"have the {file.noun} made {times.shown(at)}"
        sha256 = hashing.sha256(body)
        entry = watching.again(
            STORE,
            file.folder,
            runs.name(at),
            sha256,
            file.fresh,
            file.name,
            now,
            step,
            said,
        )
    else:
        kept = runs.keep(file.folder, at, body)
        rows_kept = count(len(rows), "product")
        note = (
            f"kept the {file.noun} made {times.shown(at)}, {rows_kept}: "
            f"{watching.how(kept)}"
        )
        watching.end(step, note, kept.notes)
        entry = watching.record(kept)
    if got.etag:
        tags[file.listed] = got.etag
    return entry


def _parsed(
    file: _File, body: bytes, got: net.Fetched, now: datetime
) -> tuple[list[Any], datetime]:
    """Return a guide's or product list's rows, and its createdAt.

    Raises:
        watching.Broken: It isn't the expected JSON. It's set aside once per publish,
            named by the createdAt its first bytes hold, else its ETag.
    """
    try:
        doc = json.loads(body)
        rows = doc[file.rows]
        if not isinstance(rows, list):
            raise TypeError(file.rows)
        return rows, created_at(doc["createdAt"])
    except (ValueError, KeyError, TypeError, RecursionError) as e:
        created = _created(body[: net.HEAD])
        publish = runs.name(created) if created else got.etag
        why = f"{file.name}: not the expected JSON"
        raise watching.broken(
            STORE,
            file.listed,
            publish,
            file.fresh,
            file.name,
            now,
            why,
            unpacked=got.unpacked,
        ) from e


def _fetched(
    fetch: Fetch,
    url: str,
    fresh: Path,
    known: Callable[[bytes], bool],
    etag: str | None,
    step: Step,
    served: bool,
) -> net.Fetched | None:
    """Fetch a guide or product list; None when Cardmarket has none (missing).

    Raises:
        net.FetchError: The fetch failed; a 403 for a file served before says it may be
            a block.
    """
    try:
        return fetch(
            url,
            fresh,
            known,
            etag=etag,
            accept="application/json",
            progress=step.update,
            missing=missing(served),
        )
    except net.FetchError as e:
        if e.status == 403:
            why = (
                f"{e}: Cardmarket refuses a file it has served before, perhaps a block"
            )
            raise net.FetchError(why, e.kind, e.status) from e
        raise


def _never_served(log: list[dict[str, Any]], name: str, folder: Path) -> bool:
    """Say whether a product list has nothing kept and none to keep.

    Its last answer must say that Cardmarket has none.
    """
    if runs.kept(folder):
        return False
    results = [
        e["result"]
        for e in log
        if e.get("list") == name and e.get("result") not in (None, "failed")
    ]
    return bool(results) and results[-1] == "missing"


def _listed(file: _File, fetch: Fetch) -> watching.Listed:
    """Return a guide or product list as the watch asks for it (_collect)."""
    history = partial(made, file.game) if file.kind is None else None
    ask = partial(_collect, file, fetch)
    return watching.Listed(
        file.listed, f"Cardmarket {file.listed}", file.folder, ask, file.noun, history
    )


def _then(fetch: Fetch, deferred: list[watching.Listed], run: watching.Pass) -> None:
    """Look for new games (_looked); after a look, ask for what waited on it.

    That is the product lists Cardmarket has never served (deferred), then each game
    found's guide and product lists.
    """
    found = _looked(fetch, run.tracker, run.clock())
    if found is not None:
        for item in deferred:
            run.ask(item)
        for game, ref in found.items():
            for kind in (None, *KINDS):
                run.ask(_listed(_file(game, ref, kind), fetch))


def watch(
    fetch: Fetch = net.fetch_new,
    tracker: Tracker = SILENT,
    clock: Callable[[], datetime] = times.now,
    always: bool = False,
) -> watching.Watch:
    """Ask for every guide, then every game's product lists (KINDS); keep each new one.

    Each is asked when riffle.watch.cadence says its next is due, or all when always
    (the sync), each its own step; the lists not due share one line
    (riffle.watch.watching.many). Then, once a Cardmarket day, look for games Cardmarket
    has added, and ask for each found, and for the product lists Cardmarket has never
    served, so one is kept from the day it first answers (_then). A list that fails
    keeps nothing and is asked for again next run; once Cardmarket gives no answer at
    all, the lists after it fail without asking, and no run looks.
    """
    log = watching.read(STORE, clock()).entries
    known = games()
    lists = [_listed(_file(game, ref), fetch) for game, ref in known.items()]
    deferred: list[watching.Listed] = []
    for game, ref in known.items():
        for kind in KINDS:
            item = _listed(_file(game, ref, kind), fetch)
            (deferred if _never_served(log, item.name, item.folder) else lists).append(
                item
            )
    return watching.many(
        STORE,
        "Cardmarket",
        lists,
        tracker,
        clock,
        always,
        partial(_then, fetch, deferred),
    )
