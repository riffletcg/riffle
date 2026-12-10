"""riffle init, the earlier system's ingest commands, and riffle watch."""

import os
import time
from collections.abc import Callable
from functools import partial
from pathlib import Path

import typer

from riffle import config, times
from riffle.cli import _common as common
from riffle.cli._contract import USAGE, _echo, fail
from riffle.ingest.local import manabox
from riffle.ops import ingest as workflow


def _folder(given: str) -> Path:
    """Return the named vault folder, made absolute, or refuse a non-folder."""
    # An unset variable, say: as a path it would be this folder.
    if not given.strip():
        raise typer.BadParameter("no folder given")
    # abspath, not resolve: a symlinked vault keeps the path it was named by.
    try:
        folder = Path(os.path.abspath(Path(given).expanduser()))  # noqa: PTH100
    except RuntimeError as e:
        # ~name for someone with no home here
        raise typer.BadParameter(f"no folder at {given}") from e
    if not folder.is_dir():
        raise typer.BadParameter(f"no folder at {folder}")
    return folder


def init(
    given: str | None = typer.Option(
        None,
        "--vault",
        help="The folder of your Obsidian vault, written into the config.",
        show_default="asked for at a terminal when none is set",
    ),
) -> None:
    """Write a config, or name its vault, and show where everything lives.

    Without --vault, it asks for the vault when none is set and someone is at the
    terminal.
    """
    if given is None and config.load().vault is None and common._interactive():
        given = typer.prompt("Where is your Obsidian vault?")
    folder = _folder(given) if given is not None else None
    path = config.write_default()
    if folder is not None:
        try:
            config.set_vault(folder)
        except ValueError as e:
            raise typer.BadParameter(str(e)) from e
    cfg = config.load()
    typer.echo(f"config     {path}")
    typer.echo(f"vault      {cfg.vault or 'none set'}")
    if cfg.notes:
        typer.echo(f"notes      {cfg.notes}")
    typer.echo(f"data       {config.data_dir()}")
    typer.echo(f"database   {cfg.database_url}")
    for key, why in (cfg.obsolete or {}).items():
        typer.echo(f"  ! `{key}` in config is ignored: {why}", err=True)
    if cfg.old_notes:
        typer.echo(f"  ! {cfg.old_notes}", err=True)
    if cfg.vault is None:
        typer.echo(f"  ! {config.no_vault()}", err=True)


def ingest_scryfall(
    force: bool = typer.Option(
        False, help="Download and load the default cards even when they are kept."
    ),
    no_sync: bool = typer.Option(
        False, "--no-sync", help="Leave the vault as it is afterwards."
    ),
) -> None:
    """Download every new Scryfall bulk file and the set list, and load the cards.

    The platform's riffle captures collect scryfall replaces it once riffle cutover
    moves Scryfall.
    """
    from riffle.cli import sync as sync_mod

    with common._run("riffle ingest scryfall") as tracker:
        workflow.refresh(tracker, force=force)
        if no_sync:
            workflow.snapshot_prices(tracker, online=False)
        else:
            sync_mod._run_sync(tracker, offline=True)


def _said(line: str, warnings: list[str], change: manabox.Change | None) -> None:
    """Print an ingest's line, then each copy that changed, then the warnings.

    The copies are printed when there is a change to list.
    """
    if line:
        typer.echo(line)
    for each in change.lines if change else ():
        typer.echo(f"  {each}")
    for w in warnings:
        _echo(w, err=True)


def ingest_manabox(
    csv_path: Path = typer.Argument(
        None,
        help="The export to read.",
        show_default="the newest ManaBox*.csv in ~/Downloads",
    ),
    no_sync: bool = typer.Option(
        False, "--no-sync", help="Leave the vault as it is afterwards."
    ),
    diff: bool = typer.Option(
        False, "--diff", help="List every copy that changed, a line each."
    ),
) -> None:
    """Keep a ManaBox collection export with the others, and make it the collection.

    One kept already, in the data directory's manabox folder, puts that export back.
    """
    from riffle.cli import sync as sync_mod

    cfg = config.load()
    src = csv_path or manabox.newest_export(cfg.downloads)
    if src is None:
        fail("no ManaBox export in ~/Downloads — pass a path", USAGE)
    src = src.expanduser()
    why = manabox.why_not(src)
    if why:
        raise typer.BadParameter(f"{src.name} isn't a ManaBox export: {why}")
    try:
        was, _ = workflow.keep_collection(cfg)
        now, new = manabox.keep(src, cfg.manabox_exports)
    except OSError as e:
        fail(workflow.not_kept(e))
    if now == was:
        typer.echo(
            f"{src.name} is the collection already (manabox/{now.path.name}); nothing "
            "changed"
        )
        if diff:
            earlier = [k for k in manabox.kept(cfg.manabox_exports) if k.at < now.at]
            if not earlier:
                typer.echo("the first export kept, nothing to compare")
                return
            said, warnings, change = workflow.since(earlier[-1], now, earlier[-1].path)
            _said(said.removeprefix("; "), warnings, change)
        return
    said, warnings, change = workflow.since(was, now, cfg.collection_csv)
    try:
        downloads = (p.stat().st_mtime_ns for p in manabox.exports(cfg.downloads))
        workflow.copy_manabox(
            now.path, cfg.collection_csv, max([time.time_ns(), *downloads])
        )
    except OSError as e:
        fail(workflow.not_written(e, now))
    took = (
        f"{src.name} is the collection now, kept as manabox/{now.path.name}"
        if new
        else f"restored the export of {times.shown(now.at)} (manabox/{now.path.name})"
    )
    _said(took + said, warnings, change if diff else None)
    if not no_sync:
        sync_mod._resync()


def ingest_arena(
    path: Path = typer.Argument(
        ...,
        help="The export: a text list, or a CSV with a name and a count column.",
        exists=True,
        dir_okay=False,
    ),
) -> None:
    """Load an Arena collection export, which riffle own --arena checks against."""
    from riffle.ingest.local import arena

    try:
        holdings = arena.load(path.expanduser())
    except UnicodeDecodeError as e:
        raise typer.BadParameter(f"{path.name} isn't text in UTF-8") from e
    except ValueError as e:
        raise typer.BadParameter(str(e)) from e
    dest = config.load().arena_list
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_text(
        "".join(f"{h.quantity} {h.name}\n" for h in holdings), encoding="utf-8"
    )
    typer.echo(f"{len(holdings)} Arena cards -> {dest}")


def watch_cmd(
    store: str = typer.Argument(
        ...,
        help="The store whose lists to keep.",
        autocompletion=common._complete_store,
    ),
) -> None:
    """Keep every new list a store publishes, as the earlier system does.

    Each of its lists is asked for once, and a new one kept whole or as a difference
    against its run's first (Scryfall's files as served). The jobs (riffle schedule
    watch) run this every 5 minutes; tcgcsv, Cardmarket, MTGJSON, GoatBots, and Scryfall
    ask only when their next list is due, as learned from their own lists and checks.
    The platform's riffle captures collect replaces it as riffle cutover moves each
    source.
    """
    from riffle.watch import watching

    if store not in watching.STORES:
        stores = ", ".join(watching.STORES)
        raise typer.BadParameter(
            f"'{store}' has no lists to watch; the stores: {stores}"
        )
    # A failed step exits 1 on leaving.
    with (
        common._tracked(f"riffle watch {store}") as tracker,
        workflow.job(store, tracker, store) as asked,
    ):
        if asked:
            _watcher(store)(tracker=tracker)


def _watcher(store: str) -> Callable[..., object]:
    """Return a store's watch, one of watching.STORES."""
    from riffle.ingest.remote import (
        cardmarket,
        goatbots,
        mtgjson,
        pricelists,
        scryfall,
        tcgcsv,
    )

    watchers: dict[str, Callable[..., object]] = {
        "cardkingdom": partial(pricelists.watch, pricelists.CARD_KINGDOM),
        "manapool": partial(pricelists.watch, pricelists.MANA_POOL),
        "cardmarket": cardmarket.watch,
        "tcgcsv": tcgcsv.watch,
        "mtgjson": mtgjson.watch,
        "goatbots": goatbots.watch,
        "scryfall": scryfall.watch,
    }
    return watchers[store]
