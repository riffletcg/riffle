"""riffle status and check: what the earlier system has kept, and if it is right."""

from pathlib import Path
from typing import Annotated, Any

import typer

from riffle import config, times, vault
from riffle.cli import _common as common
from riffle.cli._contract import FOUND, Json, document, fail, one_of
from riffle.common.words import count
from riffle.ingest.local import manabox, precons
from riffle.ops.status import DAYS


def status_cmd(
    days: Annotated[
        int,
        typer.Option("--days", "-d", min=1, max=90, help="The days each strip shows."),
    ] = DAYS,
    json: Json = False,
) -> None:
    """Show what the earlier system kept, by source and by day, with gaps marked.

    Then the MTGO backlog, the scheduled jobs, the store's size and free disk, and the
    backup. Reads only; exits 3 if a source's files can't be read. The platform's riffle
    jobs status replaces it as riffle cutover moves each source.
    """
    from riffle.ops import status

    found = status.gather(times.now(), days, config.data_dir())
    if json:
        document(found)
    else:
        for line in status.lines(found):
            typer.echo(line)
    if not found.readable:
        raise typer.Exit(FOUND)


CHECKS = ("prices", "vault", "collection")


def check_cmd(
    what: Annotated[
        str,
        typer.Argument(
            help="What to check: prices, vault, or collection.",
            **one_of(CHECKS, argument=True),
        ),
    ] = "prices",
    json: Json = False,
) -> None:
    """Check the earlier system's kept files, the vault's card links, or the collection.

    prices checks every kept price file: filed under the day its own stamp says, and
    made before it was fetched. vault checks every card link in the notes opens the
    card's note. collection lists the copies read as their precon box's printing, and
    those a box holds that the collection doesn't record as it. Reads only, but for the
    precon boxes' lists Riffle keeps; exits 3 if anything is wrong.
    """
    if what == "vault":
        _check_vault(json)
    elif what == "collection":
        _check_collection(json)
    else:
        _check_prices(json)


def _check_prices(json: bool) -> None:
    """Check every kept price file, and say the days the jobs started too few runs."""
    from riffle.ops import checks, status

    reports = checks.run()
    short, unread = status.job_warnings(times.now())
    jobs = short + unread
    if json:
        sources = [
            vars(rep) | {"days": sorted(rep.days), "summary": rep.summary()}
            for rep in reports
        ]
        document({"sources": sources, "jobs": jobs})
    else:
        for rep in reports:
            typer.echo(f"{rep.source:<14}{rep.summary()}")
            for note in rep.notes:
                typer.echo(f"{'':<14}{note}")
            for problem in rep.problems:
                typer.echo(f"  ! {problem}", err=True)
        for n, line in enumerate(jobs):
            typer.echo(f"{'jobs' if n == 0 else '':<14}{line}")
    wrong = sum(len(rep.problems) for rep in reports)
    if wrong:
        fail(f"{count(wrong, 'price file')} dated wrong", FOUND)
    if unread:
        raise typer.Exit(FOUND)


def _check_vault(json: bool) -> None:
    """Name each card link that can't open the card's note as written.

    Also name each card name another note has.
    """
    from riffle.common.links import safe_name, written
    from riffle.export import cards

    root, notes_dir, mtg = common._vault(config.load())
    with common._catalog() as cat:
        found = cards.gather(vault.linking(notes_dir))
        own = cards.gather(vault.riffle_notes(mtg))
        links = cards.sort(found, cat, vault.names(root), own)
    if json:
        misses = {
            target: {"write": fix, "notes": notes}
            for target, (fix, notes) in links.misses.items()
        }
        document(
            {
                "cards": len(links.cards),
                "misses": misses,
                "taken": links.taken,
                "clashes": links.clashes,
            }
        )
    else:
        typer.echo(
            f"card links: {count(len(links.cards), 'card')} linked in "
            f"{config.tilde(notes_dir)}"
        )
        for target, (fix, notes) in links.misses.items():
            typer.echo(
                f"  ! {written(target)} in {count(notes, 'note')}: write {fix}",
                err=True,
            )
        for name, path in links.taken.items():
            typer.echo(
                f"  ! {name}: {config.tilde(path)} has that name, so the card has no "
                "note",
                err=True,
            )
        for name, other in links.clashes.items():
            typer.echo(
                f"  ! {name}: its note would be {safe_name(name)}, which names "
                f"{other}; no note",
                err=True,
            )
    broken, without = len(links.misses), len(links.taken) + len(links.clashes)
    if broken or without:
        fail(
            f"{count(broken, 'link')} can't open the card's note; "
            f"{count(without, 'linked card')} without a note",
            FOUND,
        )
    if not json:
        typer.echo("every card link opens the card's note")


def _check_collection(json: bool) -> None:
    """Say how the collection reads against the precon boxes the deck notes register.

    First how many ManaBox exports are kept, then each copy read as its precon box's
    printing, then each copy a box holds that isn't recorded as the box's printing, with
    where the card is recorded instead. A box that can't be read is wrong; a copy not
    found isn't, since a card may have left its box.
    """
    cfg = config.load()
    mtg = common._mtg_dir(cfg)
    if not cfg.collection_csv.exists():
        fail(common.NO_COLLECTION)
    boxes = precons.load(vault.precon_boxes(mtg))
    with common._setup(boxes) as (_, _, inv):
        copies = sum(h.quantity for h in inv.holdings)
        exports = manabox.kept(cfg.manabox_exports)
        if json:
            document(
                _collection(cfg.collection_csv, copies, exports, boxes, inv.corrected)
            )
        else:
            _say_collection(cfg, copies, exports, boxes, inv.corrected)
    for problem in boxes.problems:
        typer.echo(f"  ! {problem}", err=True)
    if boxes.problems:
        fail(
            f"{count(len(boxes.problems), 'precon box', 'precon boxes')} can't be read",
            FOUND,
        )


def _collection(
    csv: Path,
    copies: int,
    exports: list[manabox.Kept],
    boxes: precons.Boxes,
    corrected: precons.Corrected | None,
) -> dict[str, Any]:
    """Return the collection check as one JSON document, leaving out the holdings."""
    return {
        "collection": csv,
        "copies": copies,
        "exports": [{"at": each.at, "path": each.path} for each in exports],
        "boxes": len(boxes.boxes),
        "printings": corrected.printings if corrected else None,
        "fixes": corrected.fixes if corrected else [],
        "short": corrected.short if corrected else [],
        "problems": boxes.problems,
    }


def _say_collection(
    cfg: config.Config,
    copies: int,
    exports: list[manabox.Kept],
    boxes: precons.Boxes,
    c: precons.Corrected | None,
) -> None:
    """Print the collection check as riffle check collection says it."""
    typer.echo(f"collection: {copies:,} copies in {config.tilde(cfg.collection_csv)}")
    typer.echo(
        f"exports kept: {len(exports)}, newest {times.shown(exports[-1].at)}, "
        f"in {config.tilde(cfg.manabox_exports)}"
        if exports
        else "exports kept: none yet"
    )
    if c is None and not boxes.problems:
        typer.echo(
            "precon boxes: none registered (a deck note's source: precon:<box> "
            "registers one)"
        )
    elif c is not None:
        typer.echo(
            f"precon boxes: {len(boxes.boxes)}, {c.printings:,} printings, basic lands "
            "aside"
        )
        fixed = sum(f.copies for f in c.fixes)
        typer.echo(
            "read as their box's printing, recorded under another with the same art: "
            f"{fixed:,}"
        )
        for f in c.fixes:
            typer.echo(
                f"  {f.name}: {f.recorded} → {f.read_as}, {f.copies} "
                f"({', '.join(f.boxes)})"
            )
        short = sum(s.copies for s in c.short)
        typer.echo(f"not found as their box's printing: {short:,}")
        for s in c.short:
            where = (
                f"recorded as {', '.join(s.elsewhere)}, other art"
                if s.elsewhere
                else "no other copy"
            )
            typer.echo(
                f"  {s.name}: {s.place}, {s.copies} ({', '.join(s.boxes)}); {where}"
            )
