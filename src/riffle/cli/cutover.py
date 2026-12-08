"""riffle cutover: move the earlier system's readers, then its collectors, and back.

Each moves on its own, one at a time.
"""

from pathlib import Path
from typing import TYPE_CHECKING, Annotated, Any

import typer

from riffle.cli._contract import (
    FAILED,
    FOUND,
    DataDir,
    Json,
    _echo,
    document,
    group,
    walk,
)
from riffle.cli.captures import (
    Day,
    Recorded,
    day_or_yesterday,
    read_in,
    recorded_folder,
    told,
)

if TYPE_CHECKING:
    from collections.abc import Callable

    from riffle.jobs.cutover import Moved, Reader

app = group(
    "Move the earlier system's readers, then its collectors, to the platform one at a "
    "time, and back."
)

Units = Annotated[
    Path | None,
    typer.Option(
        "--units",
        help="The folder the units are written to, in place of the scheduler's.",
    ),
]
TablePath = Annotated[
    Path | None,
    typer.Option("--table", help="A table of jobs, in place of the one shipped."),
]


def _commands() -> set[str]:
    """Return every command the executable has, as it is typed."""
    from riffle.cli import app as executable

    return set(dict(walk(typer.main.get_command(executable))))


def _reader(name: str) -> "Reader":
    """Return the earlier system's reader of a name, or refuse a name that is none."""
    from riffle.jobs import cutover

    held = {each.name: each for each in cutover.READERS}
    if name not in held:
        raise typer.BadParameter(f"{name} is not a reader; there are {', '.join(held)}")
    return held[name]


def _installer(
    table: Path | None, folder: Path | None, data_dir: Path | None
) -> "Callable[[Moved], object]":
    """Return what installs the platform's jobs for what has moved."""
    from riffle.jobs import cutover, tools, units
    from riffle.jobs import table as tables

    def install(moved: "Moved") -> object:
        held = cutover.collecting(tables.read(table), moved)
        return units.install(held, units.target(data_dir, folder), runner=tools.run)

    return install


def _config() -> Path:
    from riffle import config

    return config.config_path()


def _said(each: dict[str, Any]) -> str:
    if each["moved"]:
        return "moved"
    return "waits on " + "; ".join(each["waits"]) if each["waits"] else "ready to move"


@app.command("status")
def cutover_status(json_: Json = False, data_dir: DataDir = None) -> None:
    """Say what each reader's move and each source's collector move waits on.

    Exits 3 while any waits.
    """
    from riffle.common import times
    from riffle.jobs import cutover

    now = times.now()
    moved = cutover.read(data_dir) or cutover.Moved()
    evidence = cutover.evidence(data_dir)
    fed = cutover.feeds(cutover.DATASETS, data_dir)
    commands = _commands()
    readers: dict[str, dict[str, Any]] = {
        each.name: {
            "replaced_by": each.replaced_by,
            "moved": moved.readers.get(each.name),
            "waits": []
            if each.name in moved.readers
            else cutover.waiting(each, fed, evidence, commands, now),
        }
        for each in cutover.READERS
    }
    sources = sorted({each.source for each in evidence.values()})
    collectors: dict[str, dict[str, Any]] = {
        source: {
            "moved": moved.collectors.get(source),
            "waits": []
            if source in moved.collectors
            else cutover.blocking(source, moved, fed, evidence),
        }
        for source in sources
    }
    if json_:
        document({"readers": readers, "collectors": collectors, "gaps": moved.gaps})
    else:
        for title, held in (("reader", readers), ("collector", collectors)):
            for name, each in held.items():
                _echo(f"{title} {name}: {_said(each)}")
    if any(each["waits"] for each in (*readers.values(), *collectors.values())):
        raise typer.Exit(FOUND)


@app.command("shadow")
def cutover_shadow(
    folder: Recorded = None,
    day: Day = None,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Read in a day of the earlier collectors' exchanges, then compare each feed.

    Each feed is compared with the earlier system's.

    Each source with a folder of recorded exchanges is read in first; with no folder,
    what the store holds is compared, through the end of the day. Each feed's evidence
    is kept for `riffle cutover status`. Exits 1 when a body is not what the recorder
    says it wrote, and 3 when a publication of the day differs from the earlier system's
    and no expected difference explains it.
    """
    from riffle import curation
    from riffle.common import times
    from riffle.jobs import comparison, cutover

    which = day_or_yesterday(day)
    recorded = recorded_folder(folder)
    read = []
    if recorded is not None:
        held = sorted(
            source for source in curation.sources() if (recorded / source).is_dir()
        )
        read = [read_in(source, recorded, which, data_dir) for source in held]
    done = comparison.compare(which, data_dir)
    today = [
        each
        for each in done.differences
        if done.on_the_day(each.at) and not each.reason
    ]
    clean = sum(
        done.on_the_day(at) for each in done.evidence.values() for at in each.clean
    )
    if json_:
        document(
            {
                "day": which.isoformat(),
                "read": [vars(each) for each in read],
                "evidence": [
                    cutover.plain(done.evidence[feed]) for feed in sorted(done.evidence)
                ],
                "differences": done.differences,
            }
        )
    else:
        for ingested in read:
            told(ingested, which)
        for found in today:
            _echo(
                f"{found.feed}: kept by the {found.side}, at {times.stamp(found.at)}, "
                f"sha256 {found.sha256}"
            )
        _echo(
            f"{which}: {len(done.evidence)} feeds compared, {clean} clean publishes, "
            f"{len(today)} differences unexplained"
        )
    if any(each.refused for each in read):
        raise typer.Exit(FAILED)
    if today:
        raise typer.Exit(FOUND)


@app.command("move-reader")
def cutover_move_reader(
    name: Annotated[
        str, typer.Argument(help="The reader, as `riffle cutover status` names it.")
    ],
    data_dir: DataDir = None,
) -> None:
    """Record that a reader now reads the platform's builds.

    Everything it reads must be at parity first.
    """
    from riffle.common import times
    from riffle.jobs import cutover

    reader = _reader(name)
    fed = cutover.feeds(reader.datasets, data_dir)
    cutover.move_reader(
        reader, fed, cutover.evidence(data_dir), _commands(), times.now(), data_dir
    )
    _echo(f"{reader.name} has moved; use {reader.replaced_by}")


@app.command("move-collector")
def cutover_move_collector(
    source: Annotated[str, typer.Argument(help="The source whose collector moves.")],
    table: TablePath = None,
    folder: Units = None,
    data_dir: DataDir = None,
) -> None:
    """Skip a source's earlier collector and install the platform's, in one step."""
    from riffle.common import times
    from riffle.jobs import cutover

    fed = cutover.feeds(cutover.DATASETS, data_dir)
    install = _installer(table, folder, data_dir)
    cutover.move_collector(
        source,
        fed,
        cutover.evidence(data_dir),
        _config(),
        install,
        times.now(),
        data_dir,
    )
    _echo(
        f"{source} is collected by the platform now, and skipped by the earlier system"
    )


@app.command("back")
def cutover_back(
    source: Annotated[
        str, typer.Argument(help="The source to hand back to the earlier collector.")
    ],
    table: TablePath = None,
    folder: Units = None,
    data_dir: DataDir = None,
) -> None:
    """Hand a source back to the earlier collector, and record the gap it leaves."""
    from riffle.common import times
    from riffle.jobs import cutover

    cutover.back(
        source, _config(), _installer(table, folder, data_dir), times.now(), data_dir
    )
    _echo(f"{source} is collected by the earlier system again; the gap is recorded")
