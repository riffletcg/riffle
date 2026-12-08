"""riffle sync: the earlier system's daily run, and the vault watched for changes."""

from pathlib import Path

import typer

from riffle import config, times, vault
from riffle import sync as syncmod
from riffle.cli import _common as common
from riffle.cli import prices
from riffle.cli._contract import _echo, fail
from riffle.ingest.local import manabox
from riffle.ingest.remote import tcgcsv
from riffle.ops import sync as workflow
from riffle.progress import Tracker, failure


def _some(names: list[str], most: int = 10) -> str:
    """Return the names, or the first ten and how many more.

    A sync after the lists move removes thousands.
    """
    more = f" and {len(names) - most:,} more" if len(names) > most else ""
    return ", ".join(names[:most]) + more


class _Output:
    """What a sync says as it goes, on the terminal."""

    def prices(self, snapshot: tcgcsv.Snapshot) -> None:
        prices._summary(snapshot)

    def no_collection(self) -> None:
        _echo(common.NO_COLLECTION, err=True)

    def synced(self, result: syncmod.SyncResult) -> None:
        _echo(
            f"{len(result.decks)} decks · {result.changed_notes} notes updated · "
            f"versions changed: {', '.join(result.versions) or 'none'}"
        )
        if result.moved:
            _echo(f"moved version logs beside their lists: {_some(result.moved)}")
        if result.card_notes:
            c = result.card_notes
            _echo(
                f"card notes: {c.cards:,} ({c.written:,} written, {c.removed:,} "
                "removed)"
            )
        elif result.cards_removed:
            _echo(f"card notes: off ({result.cards_removed:,} removed)")
        if result.removed:
            _echo(f"removed stale generated notes: {_some(result.removed)}")
        for w in result.warnings:
            _echo(f"  ! {w}", err=True)


def _run_sync(tracker: Tracker, offline: bool = True) -> None:
    """Run the workflow; a missing catalog or inventory becomes a command failure."""
    try:
        workflow.run(tracker, _Output(), offline=offline)
    except workflow.Unavailable as e:
        fail(str(e))


def _resync() -> None:
    """Run an offline sync, for commands that change local data."""
    with common._run("riffle sync") as tracker:
        _run_sync(tracker, offline=True)


def sync_cmd(
    offline: bool = typer.Option(
        False, help="Skip the Scryfall refresh and the price downloads."
    ),
    watch: bool = typer.Option(
        False,
        "--watch",
        help="Fetch nothing: resync whenever a deck note is saved or a ManaBox export "
        "lands.",
    ),
    interval: float = typer.Option(
        5.0, min=1, help="Seconds between checks, with --watch."
    ),
) -> None:
    """Refresh cards, keep today's prices, load a ManaBox export, and rewrite the notes.

    It rewrites _generated/ and appends to _log/. With --watch, it resyncs from what's
    kept at every change instead, until Ctrl-C. The platform's riffle notes write
    replaces it once riffle cutover moves it, and riffle captures collect replaces its
    fetching as riffle cutover moves each source.
    """
    if watch:
        _watch_vault(interval)
        return
    with common._run("riffle sync") as tracker:
        _run_sync(tracker, offline=offline)


def _watched(cfg: config.Config) -> dict[str, float]:
    """Return everything whose change should trigger a resync, with its mtime."""
    paths = list(vault.deck_notes(common._mtg_dir(cfg)))
    paths += [cfg.collection_csv, cfg.arena_list, config.config_path()]
    newest = manabox.newest_export(cfg.downloads)
    if newest:
        paths.append(newest)
    return {str(p): p.stat().st_mtime for p in paths if p.exists()}


def _resync_and_keep_watching() -> None:
    """Resync, reporting a failure and watching on, since the next save may fix it."""
    try:
        _resync()
    except typer.Exit:
        typer.echo("resync failed; still watching", err=True)
    # Whatever stops one resync, a watch that runs for days must outlive it.
    except Exception as e:  # noqa: BLE001
        typer.echo(f"resync failed: {failure(e)}; still watching", err=True)


def _watch_vault(interval: float) -> None:
    """Resync when a deck note is saved or a ManaBox export lands. Ctrl-C to stop."""
    import time

    cfg = config.load()
    typer.echo(f"watching {common._mtg_dir(cfg)} and ~/Downloads — Ctrl-C to stop")
    _resync_and_keep_watching()
    seen = _watched(cfg)
    try:
        while True:
            time.sleep(interval)
            now = _watched(cfg)
            if now != seen:
                changed = sorted(
                    Path(p).name
                    for p in set(now) ^ set(seen)
                    | {p for p in now if seen.get(p) != now[p]}
                )
                typer.echo(
                    f"\n{times.local(times.now(), '%H:%M:%S')} changed: "
                    f"{', '.join(changed)}"
                )
                _resync_and_keep_watching()
                seen = _watched(cfg)
    except KeyboardInterrupt:
        typer.echo("\nstopped")
