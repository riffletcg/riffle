"""riffle lists: a build's or a folder's lists, shown, or written for another app."""

from typing import TYPE_CHECKING, Annotated

import typer

from riffle.cli._contract import (
    Build,
    DataDir,
    Json,
    Names,
    Source,
    _echo,
    document,
    group,
)

if TYPE_CHECKING:
    from riffle.lists import Line

app = group(
    "Show the lists a build keeps or a folder holds, or write them in the form another "
    "app imports."
)


def _line(line: "Line") -> dict[str, object]:
    return {
        "section": line.section,
        "count": line.count,
        "name": line.name,
        "item_id": line.item_id,
    }


@app.command("show")
def lists_show(
    source: Source = "owned",
    names: Names = None,
    build_id: Build = "current",
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Show each list's game, format, and card count; with one named, its lines too."""
    import riffle.lists as lists

    found = lists.chosen(source, build_id, root=data_dir, names=names or ())
    if json_:
        document(
            [
                {
                    "name": each.name,
                    "game": each.game,
                    "format": each.format,
                    "event_id": each.event_id,
                    "lines": [_line(line) for line in each.lines],
                }
                for each in found
            ]
        )
    else:
        for each in found:
            cards = sum(line.count for line in each.lines)
            _echo(
                f"{each.name}: {each.game}, {each.format or 'no format'}, {cards} cards"
            )
            if len(found) == 1:
                for line in each.lines:
                    _echo(f"    {line.section}: {line.count} {line.name}")


@app.command("write")
def lists_write(
    form: Annotated[
        str,
        typer.Argument(help="The form: moxfield, manabox, mtgo, arena, or tcgplayer."),
    ],
    source: Source = "owned",
    names: Names = None,
    build_id: Build = "current",
    data_dir: DataDir = None,
) -> None:
    """Write each list in the form another app imports, one after another."""
    import riffle.lists as lists

    if form not in lists.FORMS:
        raise typer.BadParameter(
            f"{form!r} is not one of {', '.join(map(repr, lists.FORMS))}."
        )
    found = lists.chosen(source, build_id, root=data_dir, names=names or ())
    written = [
        lists.write(
            each.lines, form, release=lists.release(each.game, build_id, root=data_dir)
        )
        for each in found
    ]
    _echo("\n".join(written).rstrip("\n"))
