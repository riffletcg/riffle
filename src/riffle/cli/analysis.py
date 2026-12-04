"""riffle analysis: run an analysis over a build's lists, and check or keep a run's folder.

Each analysis writes its tables, its charts, a README with its decisions and sources, and its
run record into a folder of its own, outside the repository, and reads the build only.
"""

from pathlib import Path
from typing import Annotated

import typer

from riffle.cli._common import _echo
from riffle.cli._contract import FOUND, DataDir, Json, document, failing

app = typer.Typer(help="Analyses of a build's lists.", no_args_is_help=True)

Source = Annotated[
    str,
    typer.Option("--lists", help="Whose lists: owned, published, or a folder or file of list files."),
]
Names = Annotated[
    list[str] | None, typer.Option("--list", help="A list to read, by name; every list when none is given.")
]
Build = Annotated[str, typer.Option("--build", help="The build to read; the current one when not given.")]


def _pairs(given: list[str]) -> dict[str, str]:
    """Read ``name=value`` settings."""
    found = {}
    for each in given:
        name, sign, value = each.partition("=")
        if not sign or not name:
            raise typer.BadParameter(f"{each!r} is not name=value")
        found[name.strip()] = value.strip()
    return found


@app.command("list")
def analysis_list(json_: Json = False) -> None:
    """Name every analysis, what it answers, and the parameters it takes."""
    from riffle.analysis import running

    held = [running.analysis(name) for name in sorted(running.ANALYSES)]
    if json_:
        document(
            [
                {
                    "name": each.name,
                    "summary": each.summary,
                    "seeded": each.seeded,
                    "parameters": [
                        {"name": p.name, "kind": p.kind.__name__, "default": p.default, "help": p.help}
                        for p in each.parameters
                    ],
                }
                for each in held
            ]
        )
    else:
        for each in held:
            _echo(f"{each.name}: {each.summary}")
            for p in each.parameters:
                _echo(f"    {p.name} ({p.kind.__name__}, {p.default!r}): {p.help}")


@app.command("run")
def analysis_run(
    name: Annotated[str, typer.Argument(help="The analysis, as `riffle analysis list` names it.")],
    source: Source = "owned",
    names: Names = None,
    settings: Annotated[
        list[str] | None, typer.Option("--set", help="A parameter, as name=value; repeat for more.")
    ] = None,
    seed: Annotated[int | None, typer.Option("--seed", help="The seed of an analysis that draws.")] = None,
    build_id: Build = "current",
    out: Annotated[
        Path | None,
        typer.Option("--out", help="The folder to write, new or empty."),
    ] = None,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Run an analysis and write its report and run record to a folder of its own."""
    from riffle.analysis import running

    with failing():
        try:
            done = running.perform(
                name,
                build_id=build_id,
                root=data_dir,
                source=source,
                names=names or (),
                parameters=_pairs(settings or []),
                seed=seed,
                out=out,
            )
        except running.Refused as e:
            raise typer.BadParameter(str(e)) from e
    if json_:
        document(
            {
                "analysis": name,
                "folder": done.folder,
                "run_id": done.run_id,
                "title": done.report.title,
                "summary": done.report.summary,
            }
        )
    else:
        for each in done.report.summary:
            _echo(each)
        _echo(f"wrote {done.folder} (run {done.run_id})")


@app.command("verify")
def analysis_verify(
    folder: Annotated[Path, typer.Argument(help="A run's folder.", exists=True, file_okay=False)],
    run_id: Annotated[str, typer.Argument(help="The run's id, as it was cited.")],
    json_: Json = False,
) -> None:
    """Check that a folder holds the run cited, its outputs unchanged. Exits 3 on a mismatch."""
    from riffle.analysis import run_record

    with failing():
        wrong = run_record.verify(folder, run_id)
    if json_:
        document({"folder": folder, "run_id": run_id, "mismatches": wrong})
    else:
        for each in wrong:
            _echo(each)
        _echo(f"{folder}: {'differs from' if wrong else 'holds'} run {run_id}")
    if wrong:
        raise typer.Exit(FOUND)


@app.command("pin")
def analysis_pin(
    folder: Annotated[Path, typer.Argument(help="A run's folder.", exists=True, file_okay=False)],
    data_dir: DataDir = None,
) -> None:
    """Keep a cited run's outputs in the store beside its record."""
    from riffle.analysis import run_record

    with failing():
        kept = run_record.pin(folder, data_dir)
    _echo(f"kept in {kept}")
