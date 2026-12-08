"""The private picture cache: a picture of each piece of art, kept on this machine only.

    wanted(printings)
        which pictures to keep: one for each piece of art
    fetch(wanted, sources)
        ask each source for the pictures not yet kept, at its pace
    path(illustration_id, game)
        where a picture is kept
    leaked(folder)
        any picture a folder about to be released holds

The cache is for two uses: building the recognition index, and showing a person the
picture beside a row while curating. It lives under the data directory's ``pictures``
folder, one folder a game, so a game's pictures can be deleted together. It is not the
capture store, is not backed up, and is never released: a picture can always be fetched
again, and a release or a table contract that holds one is refused by ``refuse``.

A run keeps each picture as it comes and stops asking a source that asks it to wait,
saying until when, so the next run starts where this one stopped. A picture already kept
is never asked for again.
"""

import time
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass, field
from datetime import datetime
from pathlib import Path
from typing import Any
from urllib.parse import urlsplit

from riffle.common import files, times
from riffle.common.errors import RiffleError
from riffle.sources.http import Client
from riffle.sources.pace import Budget, Pace, allow
from riffle.sources.pictures import Outcome, Pictures, Served, kind

STATE = "state.json"
"""Each source's pause, kept beside the pictures so a later run honours it."""
FEED = "pictures"


class Leaked(RiffleError):
    """A folder about to be released or published holds a picture."""


@dataclass(frozen=True)
class Wanted:
    """A picture to keep: the art it shows, its game, and where it is served."""

    game: str
    illustration_id: str
    url: str


@dataclass
class Fetched:
    """What a run of ``fetch`` did."""

    kept: list[Wanted] = field(default_factory=list)
    already: int = 0
    """How many were in the cache before the run."""
    missing: list[Wanted] = field(default_factory=list)
    """Those the source said it does not have."""
    failed: dict[str, str] = field(default_factory=dict)
    """Each picture's address that could not be kept, with why."""
    stopped: dict[str, str] = field(default_factory=dict)
    """Each source that was not asked, or not asked further, with why."""


def wanted(printings: Iterable[Mapping[str, Any]]) -> list[Wanted]:
    """Choose one picture of each piece of art from a catalog's printings.

    Each piece of art is pictured by a printing that has a picture: one that is not foil
    where there is one, and of those the first by its id, so the choice never depends on
    the order the rows come in.
    """
    chosen: dict[tuple[str, str], tuple[tuple[bool, str], str]] = {}
    for row in printings:
        art, url = row.get("illustration_id"), row.get("image_url")
        if art and url:
            rank = ("nonfoil" not in (row.get("finishes") or ()), row["product_id"])
            key = (row["game_id"], art)
            if key not in chosen or rank < chosen[key][0]:
                chosen[key] = (rank, url)
    return [
        Wanted(game, art, url) for (game, art), (_rank, url) in sorted(chosen.items())
    ]


def path(illustration_id: str, game: str, *, root: Path | None = None) -> Path:
    """Return where a piece of art's picture is kept, whether or not it is there yet."""
    return files.layout(root).pictures / game / illustration_id[:2] / illustration_id


def _host(url: str) -> str:
    return urlsplit(url).hostname or ""


def _paused(state: Mapping[str, Any], source: str, now: datetime) -> datetime | None:
    until = state.get(source)
    return None if until is None or times.parse(until) <= now else times.parse(until)


def fetch(
    wanted: Sequence[Wanted],
    sources: Sequence[Served],
    *,
    root: Path | None = None,
    clock: Callable[[], datetime] = times.now,
    sleep: Callable[[float], None] = time.sleep,
    client: Callable[[Served], Client] | None = None,
) -> Fetched:
    """Keep every wanted picture the cache lacks, asking each source at its pace.

    Args:
        wanted: The pictures to keep.
        sources: What each source says of the pictures it serves. A picture is asked of
            the source whose picture hosts name the host it is served from.
        root: The data directory; the one in use when not given.
        clock: The clock.
        sleep: Waits so many seconds; the clock given must move by as much.
        client: Makes the client a source is asked through; one for its hosts when not
            given.
    """
    folder = files.layout(root).pictures
    state: dict[str, str] = files.read_json(folder / STATE, {})
    done = Fetched()
    owed = [
        each
        for each in wanted
        if not path(each.illustration_id, each.game, root=root).exists()
    ]
    done.already = len(wanted) - len(owed)
    for served in sources:
        mine = [each for each in owed if _host(each.url) in served.hosts]
        if mine:
            _run(served, mine, state, done, root, clock, sleep, client)
    for each in owed:
        if not any(_host(each.url) in served.hosts for served in sources):
            done.failed[each.url] = "no source serves pictures from its host"
    if state:
        files.write_json(folder / STATE, state)
    return done


def _run(
    served: Served,
    mine: Sequence[Wanted],
    state: dict[str, str],
    done: Fetched,
    root: Path | None,
    clock: Callable[[], datetime],
    wait: Callable[[float], None],
    client: Callable[[Served], Client] | None,
) -> None:
    """Ask a source for its owed pictures until all are kept or it must not be asked."""
    if served.held:
        done.stopped[served.source] = f"held: {served.held}"
        return
    paused = _paused(state, served.source, clock())
    if paused is not None:
        done.stopped[served.source] = f"asked to wait until {times.stamp(paused)}"
        return
    asks = client(served) if client else Client(served.hosts, clock=clock)
    source = Pictures(served, asks, clock)
    pace, budget = Pace(), Budget()
    try:
        for each in mine:
            verdict = allow(served.limits, pace, budget, {}, FEED, clock())
            while not verdict.ok and verdict.spacing and verdict.until is not None:
                wait((verdict.until - clock()).total_seconds())
                verdict = allow(served.limits, pace, budget, {}, FEED, clock())
            if not verdict.ok:
                done.stopped[served.source] = verdict.why
                return
            pace.sent(clock(), served.limits)
            answer = source.fetch(each.url)
            if answer.outcome is Outcome.PICTURE:
                files.atomic_write(
                    path(each.illustration_id, each.game, root=root), answer.body
                )
                done.kept.append(each)
            elif answer.outcome is Outcome.MISSING:
                done.missing.append(each)
            elif answer.outcome is Outcome.THROTTLED:
                until = pace.throttled(
                    clock(), served.limits, answer.detail, answer.not_before
                )
                state[served.source] = times.stamp(until)
                done.stopped[served.source] = (
                    f"asked to wait until {times.stamp(until)}"
                )
                return
            else:
                done.failed[each.url] = answer.detail
    finally:
        if client is None:
            asks.close()


def leaked(folder: Path, *, root: Path | None = None) -> list[Path]:
    """Return files under a folder that are pictures or lie in the picture cache."""
    cache = files.layout(root).pictures.resolve()
    found = []
    for each in sorted(folder.rglob("*")):
        if each.is_file():
            real = each.resolve()
            with real.open("rb") as f:
                head = f.read(16)
            if real.is_relative_to(cache) or kind(head):
                found.append(each)
    return found


def refuse(folder: Path, *, root: Path | None = None) -> None:
    """Stop a folder that holds a picture from being released or published.

    Raises:
        Leaked: The folder holds a picture, or a link into the picture cache.
    """
    found = leaked(folder, root=root)
    if found:
        named = ", ".join(str(each.relative_to(folder)) for each in found[:5])
        raise Leaked(
            f"{folder} holds {len(found)} pictures, which are never released: {named}"
        )
