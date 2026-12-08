"""Share terminal handling, catalog access, and command completion."""

import sys
from collections.abc import Iterable, Iterator
from contextlib import ExitStack, contextmanager
from datetime import UTC, datetime
from pathlib import Path
from typing import Annotated

import typer

from riffle import config, vault
from riffle import sync as syncmod
from riffle.cli._contract import USAGE, _echo, fail
from riffle.common.errors import RiffleError
from riffle.common.tracker import elapsed
from riffle.ingest.local import manabox, precons
from riffle.models import Deck
from riffle.ops.schedule import jobs
from riffle.progress import LogTracker, Tracker, Watched, open_tracker
from riffle.store import Catalog

# The shell runs `riffle` itself on every Tab press and offers what these return. When
# nothing matches, Typer's zsh script falls back to file names, so a path still
# completes.


def _offer(values: Iterable[str], incomplete: str) -> list[str]:
    return [v for v in values if v.startswith(incomplete)]


def _deck_names() -> list[str]:
    """Return what `riffle decks` lists; nothing when the vault can't be read.

    This keeps a traceback out of the middle of a prompt.
    """
    try:
        mtg = config.load().mtg_dir
        return [d.slug for d in vault.decks(mtg)] if mtg else []
    except (OSError, ValueError, RiffleError):
        return []


def _complete_deck(incomplete: str) -> list[str]:
    return _offer(_deck_names(), incomplete)


def _complete_deck_or_all(incomplete: str) -> list[str]:
    return _offer([*_deck_names(), ALL], incomplete)


def _complete_legal_format(incomplete: str) -> list[str]:
    from riffle.analysis.legality import FORMAT_RULES

    return _offer(FORMAT_RULES, incomplete)


def _complete_store(incomplete: str) -> list[str]:
    from riffle.watch import watching

    return _offer(list(watching.STORES), incomplete)


ALL = "all"
NO_COLLECTION = (
    "no collection yet — export from ManaBox to ~/Downloads, or: riffle ingest "
    "manabox <csv>"
)

DeckRef = Annotated[
    str,
    typer.Argument(
        help="Deck note slug (krenko-goblins) or a path to .md/.txt",
        autocompletion=_complete_deck,
    ),
]


DecksRef = Annotated[
    str,
    typer.Argument(
        help="Deck note slug (krenko-goblins), a path to .md/.txt, or all",
        autocompletion=_complete_deck_or_all,
    ),
]


@contextmanager
def _catalog() -> Iterator[Catalog]:
    """Open the card catalog for the block, or end the command saying what to run."""
    from riffle.store import postgres

    with ExitStack() as stack:
        try:
            cat = stack.enter_context(postgres.open_catalog())
        except postgres.Unavailable as e:
            fail(str(e))
        yield cat


@contextmanager
def _tracked(title: str) -> Iterator[Tracker]:
    """Show a command's steps as they run, and end it exiting 1 when one of them failed.

    A failed step doesn't stop the command: it finishes its work, then names what failed
    and exits 1, so the scheduled job's last exit shows it. A run written as plain
    lines, a scheduled job's, ends with a closing line saying how it exited, whatever
    ended it (riffle.ops.joblogs reads it back), and a failed one tells the owner first
    (riffle.ops.schedule.jobs.ended). Inside the block, print with _echo, not
    typer.echo.
    """
    log: LogTracker | None = None
    code = 1
    failed: list[str] = []
    try:
        with open_tracker(title) as tracker:
            log = tracker if isinstance(tracker, LogTracker) else None
            watched = Watched(tracker)
            failed = watched.failed
            yield watched
        if watched.failed:
            n = len(watched.failed)
            fail(f"{n} step{'s' * (n != 1)} failed: {', '.join(watched.failed)}")
        code = 0
    except typer.Exit as e:
        code = e.exit_code
        raise
    finally:
        if log is not None:
            unsent = jobs.ended(title, code, failed)
            if unsent:
                log.step("failure notice").warn(f"not sent: {unsent}")
            log.footer(code)


def _lock_path() -> Path:
    return config.data_dir() / "sync.lock"


def _holder(path: Path) -> str:
    """Return who holds the run lock, as written in it, for the waiting message."""
    import json

    try:
        held = json.loads(path.read_text(encoding="utf-8"))
        since = datetime.fromisoformat(held["since"]).astimezone()
        return f"{held['command']} (pid {held['pid']}), running since {since:%H:%M %Z}"
    except (OSError, ValueError, KeyError, TypeError):
        return "another riffle run"


@contextmanager
def _one_at_a_time(tracker: Tracker, command: str) -> Iterator[None]:
    """Hold the run lock so one run at a time writes prices, the catalog, and the vault.

    Runs share download names (.part, .new), the price log, and sync-state.json, so a
    second run waits for the first to finish, saying whose turn it is. The trickle has
    its own lock.
    """
    import fcntl
    import json
    import os
    import time

    path = _lock_path()
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a+", encoding="utf-8") as f:
        try:
            fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            _echo(f"waiting for {_holder(path)} to finish")
            step, start = tracker.step("waiting for its turn"), time.monotonic()
            fcntl.flock(f, fcntl.LOCK_EX)
            step.ok(f"after {elapsed(time.monotonic() - start)}")
        f.seek(0)
        f.truncate()
        f.write(
            json.dumps(
                {
                    "command": command,
                    "pid": os.getpid(),
                    "since": datetime.now(UTC).isoformat(),
                }
            )
        )
        f.flush()
        yield


@contextmanager
def _run(title: str) -> Iterator[Tracker]:
    """_tracked, holding the run lock (see _one_at_a_time) for the whole command."""
    with _tracked(title) as tracker, _one_at_a_time(tracker, title):
        yield tracker


def _inventory(
    cfg: config.Config, cat: Catalog, boxes: precons.Boxes | None = None
) -> syncmod.Inventory:
    """Return the collection, its misread printings corrected by the precon boxes given.

    With no boxes given, those the last sync read correct it. A file that isn't a
    ManaBox export ends the command.
    """
    try:
        return syncmod.inventory(
            cfg.collection_csv, cat, precons.cached() if boxes is None else boxes
        )
    except manabox.NotExport as e:
        fail(
            f"{e}; export the collection from ManaBox again, then: riffle ingest "
            "manabox <export>"
        )


@contextmanager
def _setup(
    boxes: precons.Boxes | None = None,
) -> Iterator[tuple[config.Config, Catalog, syncmod.Inventory]]:
    """Open the config, the catalog, and the collection (_inventory) for the block."""
    cfg = config.load()
    with _catalog() as cat:
        yield cfg, cat, _inventory(cfg, cat, boxes)


def _vault(cfg: config.Config) -> tuple[Path, Path, Path]:
    """Return the vault, its notes folder, and the deck notes' mtg/ in that.

    A command that reads the vault asks here before it opens the database, so with none
    set it stops, saying what to set.
    """
    if cfg.vault is None or cfg.notes is None or cfg.mtg_dir is None:
        fail(config.no_vault(), USAGE)
    return cfg.vault, cfg.notes, cfg.mtg_dir


def _mtg_dir(cfg: config.Config) -> Path:
    """Return the deck notes' folder, as _vault finds it."""
    return _vault(cfg)[2]


def _deck(cfg: config.Config, ref: str) -> Deck:
    """Return a deck by the path to its file or by its slug among the deck notes.

    A path needs no vault.

    A deck that isn't there, or a file that isn't a deck or can't be read, ends the
    command saying so.
    """
    try:
        found = vault.from_file(ref)
        return found if found is not None else vault.find(_mtg_dir(cfg), ref)
    except UnicodeDecodeError as e:
        fail(f"{ref} can't be read: it isn't UTF-8 ({e.reason} at byte {e.start})")
    except OSError as e:
        fail(f"{ref} can't be read: {e.strerror or e}")
    except (LookupError, ValueError) as e:
        fail(str(e))


def _decks(mtg: Path) -> list[Deck]:
    """Return each deck note's deck; a note that can't be read is named and left out."""
    unreadable: vault.Unreadable = []
    found = vault.decks(mtg, unreadable)
    for path, why in unreadable:
        _echo(f"  ! can't read {config.tilde(path)} ({why}); it is left out", err=True)
    return found


def _decks_or_one(cfg: config.Config, ref: str) -> list[Deck]:
    """Return every deck note's deck for `all`, else the one deck named."""
    return _decks(_mtg_dir(cfg)) if ref == ALL else [_deck(cfg, ref)]


def _interactive() -> bool:
    """Return whether someone can answer a question: stdin is a terminal."""
    return sys.stdin.isatty()
