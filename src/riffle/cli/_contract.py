"""The command line's contract, which every command keeps.

A command exits 0 when it did its work, 1 when the work failed, 2 when it was asked
wrongly, and 3 when it ran and a check found something, so a script can tell wrong from
broken. An error Riffle can explain ends the command in one line on standard error,
never a traceback. A command that reads takes ``--json`` and then prints one JSON
document and nothing else. ``--data-dir`` names the data directory in place of
``$RIFFLE_DATA``. Help and errors are plain text, so a bracket in a help line is printed
as written. A value chosen from a list is checked, shown, and completed by ``one_of``,
so every refusal of one reads the same.
"""

import json
import sys
from collections.abc import Iterator, Sequence
from dataclasses import asdict, is_dataclass
from datetime import datetime
from enum import Enum
from pathlib import Path
from typing import Annotated, Any, NoReturn

import typer
from typer.core import TyperGroup

from riffle.common import times
from riffle.common.errors import RiffleError

FAILED = 1
USAGE = 2
FOUND = 3


class Found(RiffleError):
    """A check found something wrong: exit ``FOUND``.

    An example is a setting a command cannot work from.
    """


DataDir = Annotated[
    Path | None,
    typer.Option(
        "--data-dir",
        help="The data directory, in place of $RIFFLE_DATA.",
        file_okay=False,
    ),
]
Json = Annotated[
    bool, typer.Option("--json", help="Print one JSON document and nothing else.")
]
Out = Annotated[
    Path | None,
    typer.Option("--out", "-o", help="Write to this file in place of standard output."),
]
Source = Annotated[
    str,
    typer.Option(
        "--lists",
        help="Whose lists: owned, published, or a folder or file of list files.",
    ),
]
Names = Annotated[
    list[str] | None,
    typer.Option(
        "--list", help="A list to read, by name; every list when none is given."
    ),
]
Build = Annotated[
    str,
    typer.Option("--build", help="The build to read; the current one when not given."),
]


def _echo(message: str = "", err: bool = False) -> None:
    """Print a line through whatever ``sys.stdout`` or ``sys.stderr`` is at the moment.

    While a command's steps are showing, those are Rich's stand-ins, which print a line
    above the running steps; ``typer.echo`` on its own finds the terminal underneath
    them and writes onto the display's last line, leaving a stale progress line behind.
    So anything printed while steps show goes through here.
    """
    typer.echo(message, file=sys.stderr if err else sys.stdout)


def fail(message: str, code: int = FAILED) -> NoReturn:
    """End the command: say why in a line on stderr; exit with the contract's code."""
    _echo(message, err=True)
    raise typer.Exit(code)


class Executable(TyperGroup):
    """The executable's top group, under which every command runs."""

    def invoke(self, ctx: Any) -> Any:
        """Run the command asked for.

        An error whose message is fit to show ends it in one line.
        """
        try:
            return super().invoke(ctx)
        except Found as e:
            fail(str(e), FOUND)
        except RiffleError as e:
            fail(str(e))


def group(summary: str, **options: Any) -> typer.Typer:
    """Return a group of commands that keeps the contract.

    It gives plain help, plain errors, and help when called bare.
    """
    settings: dict[str, Any] = {
        "no_args_is_help": True,
        "rich_markup_mode": None,
        "pretty_exceptions_enable": False,
    }
    return typer.Typer(help=summary, **(settings | options))


def walk(command: Any, name: str = "riffle") -> Iterator[tuple[str, Any]]:
    """Yield a command and every command under it, each with its name as it is typed."""
    yield name, command
    for child, each in getattr(command, "commands", {}).items():
        yield from walk(each, f"{name} {child}")


def one_of(
    values: Sequence[str], *, case_sensitive: bool = True, argument: bool = False
) -> dict[str, Any]:
    """Return what limits a parameter to these values: its check, completion, and help.

    Spread it into ``typer.Option`` or ``typer.Argument``. A value is checked as typed,
    or in lower case when the case doesn't matter, and the error names every value there
    is. An argument keeps its name in help and errors; an option shows the values in
    place of a type.
    """

    def plain(value: str) -> str:
        return value if case_sensitive else value.lower()

    def check(value: str | list[str] | None) -> str | list[str] | None:
        given = [value] if isinstance(value, str) else value or []
        wrong = [each for each in given if plain(each) not in values]
        if wrong:
            raise typer.BadParameter(
                f"{wrong[0]!r} is not one of {', '.join(map(repr, values))}."
            )
        return (
            plain(value)
            if isinstance(value, str)
            else [plain(each) for each in given]
            if value
            else value
        )

    def complete(incomplete: str) -> list[str]:
        return [each for each in values if each.startswith(plain(incomplete))]

    shown = {} if argument else {"metavar": f"<{'|'.join(values)}>"}
    return {"callback": check, "autocompletion": complete, **shown}


def write(path: Path, content: str | bytes) -> None:
    """Write a command's output to the file named, or end the command saying why not."""
    target = path.expanduser()
    try:
        if isinstance(content, bytes):
            target.write_bytes(content)
        else:
            target.write_text(content, encoding="utf-8")
    except OSError as e:
        fail(f"can't write {target}: {e.strerror or e}")


def _plain(value: object) -> Any:
    """Turn what JSON has no form for into what it has.

    A time is written as it is kept on disk, a path as text.
    """
    if isinstance(value, datetime):
        return times.stamp(value)
    if isinstance(value, Enum):
        return value.value
    if is_dataclass(value) and not isinstance(value, type):
        return asdict(value)
    return str(value)


def document(value: object) -> None:
    """Print one JSON document."""
    _echo(json.dumps(value, default=_plain, ensure_ascii=False, indent=1))


def when(text: str | None) -> datetime | None:
    """Read a time or a day a person typed; a day is its first moment in UTC."""
    if text is None:
        return None
    try:
        return times.parse(text if "T" in text else f"{text}T00:00:00Z")
    except ValueError as e:
        raise typer.BadParameter(
            f"{text} is not a day (2026-12-02) or a time with its zone"
        ) from e
