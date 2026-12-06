"""riffle notes: the owner's lists, their cards, and their formats, written as notes."""

from pathlib import Path
from typing import Annotated

import typer

from riffle.cli._common import _echo
from riffle.cli._contract import FOUND, DataDir, Json, document, failing


def notes_write(
    path: Annotated[
        Path,
        typer.Argument(help="The folder of notes; only its _generated folders are written.", file_okay=False),
    ],
    cards: Annotated[
        bool, typer.Option("--cards/--no-cards", help="Write a page for each linked card.")
    ] = True,
    build_id: Annotated[
        str, typer.Option("--build", help="The build to read; the current one when not given.")
    ] = "current",
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Write a page for each of the owner's lists, each card linked, and each format the lists name.

    A note a person wrote is read and never written, and a page is written only when what it
    says has changed. Exits 3 when a note could not be read, naming it.
    """
    from riffle import notes

    with failing():
        done = notes.export(build_id, path, cards=cards, root=data_dir)
    if json_:
        document(
            {
                "written": done.written,
                "unchanged": done.unchanged,
                "pruned": done.pruned,
                "unread": [{"path": note, "why": why} for note, why in done.unread],
            }
        )
    else:
        for note in done.written:
            _echo(f"wrote {note}")
        for note in done.pruned:
            _echo(f"pruned {note}")
        for note, why in done.unread:
            _echo(f"{note}: {why}", err=True)
        _echo(f"wrote {len(done.written)}, left {len(done.unchanged)} alone, pruned {len(done.pruned)}")
    if done.unread:
        raise typer.Exit(FOUND)
