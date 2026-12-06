"""riffle jobs: the timer jobs, their units, the status, the heartbeat, and the backups.

Also the two commands under ``captures`` that the timer jobs added: ``reconcile`` and ``sizes``.
"""

import tomllib
from pathlib import Path
from typing import TYPE_CHECKING, Annotated

import typer

from riffle.cli._common import _echo
from riffle.cli._contract import FOUND, DataDir, Json, document, failing, when

if TYPE_CHECKING:
    from riffle.captures.second import Cover
    from riffle.jobs.backup import Restored
    from riffle.jobs.settings import Settings
    from riffle.jobs.table import Table
    from riffle.sources.definition import Definition

Name = Annotated[str, typer.Argument(help="The job, by its name in the table.")]
TablePath = Annotated[
    Path | None,
    typer.Option("--table", help="A table of jobs, in place of the one shipped.", exists=True),
]
CopyName = Annotated[str, typer.Argument(help="The copy, by its name in the settings.")]


def _table(path: Path | None) -> "Table":
    from riffle.jobs import table

    with failing():
        return table.read(path)


def _job(table: "Table", name: str) -> None:
    if name not in table.jobs:
        raise typer.BadParameter(f"{name} is not a job; there are {', '.join(table.jobs)}")


def _settings() -> "Settings":
    """Read the jobs' settings from the ``[jobs]`` table of the configuration file."""
    from riffle import config
    from riffle.jobs import settings

    path = config.config_path()
    with failing():
        try:
            held = tomllib.loads(path.read_text(encoding="utf-8")) if path.exists() else {}
        except (OSError, UnicodeDecodeError, tomllib.TOMLDecodeError) as e:
            raise settings.BadSettings(f"{path} cannot be read ({e})") from e
        return settings.read(held.get("jobs"))


def _sources() -> tuple[dict[str, "Definition"], dict[str, tuple["Cover", ...]]]:
    """Return every source's definition, and the feeds of each that the second capture covers."""
    from riffle import curation
    from riffle.captures import second
    from riffle.sources import definition

    with failing():
        known = curation.sources()
        defined = {name: definition.read(table) for name, table in known.items()}
        covered = {name: second.covers(table.get("second_capture")) for name, table in known.items()}
        return defined, covered


def jobs_list(table: TablePath = None, json_: Json = False) -> None:
    """List the timer jobs: when each runs, how long it may take, and what it runs."""
    held = _table(table)
    if json_:
        document(
            [
                {
                    "name": job.name,
                    "command": list(job.command),
                    "timeout_seconds": job.timeout.total_seconds(),
                    "every_seconds": None if job.every is None else job.every.total_seconds(),
                    "at": [str(at) for at in job.at],
                    "after": list(job.after),
                    "retries": job.retries,
                    "account": job.account,
                    "credentials": list(job.credentials),
                    "runbook": job.runbook,
                }
                for job in held.jobs.values()
            ]
        )
        return
    for job in held.jobs.values():
        timers = [f"every {int(job.every.total_seconds())} s"] if job.every else []
        timers += [f"at {at} UTC" for at in job.at] + [f"after {pattern}" for pattern in job.after]
        limit = int(job.timeout.total_seconds())
        _echo(f"{job.name}: {', '.join(timers)}; at most {limit} s; {' '.join(job.command)}")


def jobs_run(
    name: Name,
    notify: Annotated[
        bool, typer.Option("--notify", help="Tell of a failure here, where the scheduler cannot.")
    ] = False,
    table: TablePath = None,
    data_dir: DataDir = None,
) -> None:
    """Run one job as its timer does: lock, run, one line in the job log, the command's exit code."""
    from riffle.jobs import monitor, running, telemetry

    held = _table(table)
    _job(held, name)
    settings = _settings()
    traces = telemetry.setup()
    try:
        with failing():
            code = running.run(
                name, table=held, root=data_dir, settings=settings, execute=running.execute, send=monitor.post
            )
            if notify and code != 0:
                monitor.notify(name, held, monitor.Monitor(settings, monitor.post), root=data_dir)
    finally:
        traces.shutdown()
    raise typer.Exit(code)


def jobs_notify(name: Name, table: TablePath = None, data_dir: DataDir = None) -> None:
    """Tell a person that a job's last run failed, once for each run of failures."""
    from riffle.jobs import monitor

    held = _table(table)
    _job(held, name)
    settings = _settings()
    with failing():
        said = monitor.notify(name, held, monitor.Monitor(settings, monitor.post), root=data_dir)
    _echo(said or f"{name}: nothing to tell")


def jobs_install(
    check: Annotated[bool, typer.Option("--check", help="Change nothing; say what differs.")] = False,
    folder: Annotated[
        Path | None,
        typer.Option("--units", help="The folder the units are written to, in place of the scheduler's."),
    ] = None,
    table: TablePath = None,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Write the scheduler's units from the table of jobs, start them, and remove dropped jobs' units.

    While the move from the earlier system is under way, a source's collector is installed only
    once it has moved (see `riffle cutover`).

    With --check nothing is changed, and the exit is 3 when a unit is missing, differs, or is extra.
    """
    from riffle.jobs import cutover, tools, units

    held = cutover.collecting(_table(table), cutover.read(data_dir))
    to = units.target(data_dir, folder)
    with failing():
        changes = units.install(held, to, check=check, runner=tools.run)
    if json_:
        document({"kind": to.kind, "folder": to.folder, "changes": changes})
    else:
        for change in changes:
            _echo(str(change))
        count = f"{len(changes)} " + ("differ" if check else "changed")
        _echo(f"{len(units.render(held, to))} {to.kind} units in {to.folder}: {count}")
    if check and changes:
        raise typer.Exit(FOUND)


def jobs_status(table: TablePath = None, json_: Json = False, data_dir: DataDir = None) -> None:
    """Say how the machine stands: what is late, what failed, and what is paused.

    Exits 3 when something is late, failed, or was killed mid-run.
    """
    from riffle.jobs import standing

    held = _table(table)
    settings = _settings()
    with failing():
        said = standing.status(held, settings, root=data_dir)
    if json_:
        document(said)
    else:
        for line in standing.lines(said):
            _echo(line)
    if said.problems:
        raise typer.Exit(FOUND)


def jobs_heartbeat(table: TablePath = None, json_: Json = False, data_dir: DataDir = None) -> None:
    """Write the heartbeat and copy it to its remote.

    Exits 3 when the collectors' newest attempt is too old for them to be asking.
    """
    from riffle.jobs import heartbeat, tools

    held = _table(table)
    settings = _settings()
    definitions, covered = _sources()
    with failing():
        done = heartbeat.beat(definitions, covered, held, settings, root=data_dir, runner=tools.run)
    if json_:
        document(done)
    else:
        where = f" and copied to {settings.heartbeat_remote}" if done.uploaded else ""
        _echo(f"heartbeat: {done.feeds} feeds, written to {done.path}{where}")
        age = "none on record" if done.age is None else f"{int(done.age.total_seconds())} s old"
        asking = "are asking" if done.alive else "are not asking"
        allowed = int(done.allowed.total_seconds())
        _echo(f"the collectors {asking}: newest attempt {age}, {allowed} s allowed")
    if not done.alive:
        raise typer.Exit(FOUND)


def jobs_snapshot(json_: Json = False) -> None:
    """Take the day's ZFS snapshot of the data's dataset; destroy daily ones older than a month."""
    from riffle.jobs import backup, tools

    settings = _settings()
    with failing():
        today, old = backup.daily(settings, runner=tools.run)
    if json_:
        document({"snapshot": today, "destroyed": old})
    else:
        _echo(f"{today}: taken; {len(old)} older than a month destroyed")


def jobs_backup(
    everything: Annotated[
        bool, typer.Option("--all", help="The nightly backup: everything that cannot be made again.")
    ] = False,
    read: Annotated[
        bool, typer.Option("--read", help="Take nothing; have each copy read back a twelfth of its data.")
    ] = False,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Back the store up to every copy the settings name."""
    from riffle.jobs import backup, tools

    if everything and read:
        raise typer.BadParameter("--all takes a backup and --read takes none: give one of them")
    settings = _settings()
    with failing():
        if read:
            part = backup.read_back(settings, root=data_dir, runner=tools.run)
            if json_:
                document({"part": part, "of": backup.PARTS})
            else:
                _echo(f"every copy checked, and part {part} of {backup.PARTS} read back")
            return
        done = backup.backup(settings, root=data_dir, everything=everything, runner=tools.run)
    if json_:
        document(done)
    elif done.skipped:
        _echo(f"no backup: {done.skipped}")
    else:
        for copied in done.copies:
            _echo(f"{copied.copy}: snapshot {copied.snapshot}")


def jobs_snapshots(copy: CopyName, json_: Json = False) -> None:
    """List the snapshots a copy holds, oldest first, to choose one to restore."""
    from riffle.common import times
    from riffle.jobs import backup, tools

    settings = _settings()
    with failing():
        held = backup.snapshots(settings, copy, runner=tools.run)
    if json_:
        document(held)
        return
    for snapshot in held:
        _echo(f"{snapshot.id}  {times.stamp(snapshot.at)}  {','.join(snapshot.tags)}")


def _restored(restored: "Restored", json_: bool, extra: dict[str, object] | None = None) -> None:
    """Print what a restore came to, and exit 3 when the restored store does not prove itself."""
    if json_:
        document({"restored": restored, "ok": restored.ok, **(extra or {})})
    else:
        for line in restored.wrong:
            _echo(line)
        proved = "reads back" if restored.ok else f"does not read back: {len(restored.wrong)} wrong"
        _echo(
            f"{restored.copy} {restored.snapshot}: {restored.captures:,} captures and"
            f" {restored.digests} digests restored; the store {proved}"
        )
    if not restored.ok:
        raise typer.Exit(FOUND)


def jobs_restore(
    copy: CopyName,
    snapshot: Annotated[str, typer.Argument(help="The snapshot's id; never `latest`.")],
    target: Annotated[Path, typer.Argument(help="An empty folder to restore into.", file_okay=False)],
    json_: Json = False,
) -> None:
    """Restore one named snapshot into an empty folder and prove the store in it.

    Exits 3 when a record, an index line, or a digest in the restored store does not match.
    """
    from riffle.jobs import backup, tools

    settings = _settings()
    with failing():
        restored = backup.restore(settings, copy, snapshot, target, runner=tools.run)
    _restored(restored, json_)


def jobs_drill(
    copy: CopyName,
    before: Annotated[
        str | None, typer.Option("--before", help="Restore the newest snapshot from before this day.")
    ] = None,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Restore a copy's newest snapshot into scratch, prove the store in it, and write it down.

    Exits 3 when the restored store does not read back.
    """
    from riffle.jobs import backup, tools

    settings = _settings()
    with failing():
        done = backup.drill(settings, copy, before=when(before), root=data_dir, runner=tools.run)
    if not json_:
        _echo(f"drill: restored in {done.seconds} s")
    _restored(done.restored, json_, {"taken": done.taken, "seconds": done.seconds})


def captures_reconcile(
    folder: Annotated[
        Path | None,
        typer.Option(
            "--from", help="A folder that holds the bucket's objects; no remote is used.", exists=True
        ),
    ] = None,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Bring what the second capture kept into the store, each thing once.

    Exits 3 when the two captures differ, a slot was lost, or something has waited two days.
    """
    from riffle.jobs import second, tools

    settings = _settings()
    definitions, _covered = _sources()
    with failing():
        done = second.reconcile(definitions, settings, root=data_dir, folder=folder, runner=tools.run)
    if json_:
        document({**vars(done), "notices": done.notices})
    else:
        for waiting in done.waiting:
            _echo(f"waiting: {waiting}")
        for notice in done.notices:
            _echo(f"notice: {notice}")
        _echo(
            f"second capture: {done.read} read; {len(done.imported)} imported, {len(done.same)} the same,"
            f" {len(done.differ)} differ, {len(done.reef_only)} this machine's only, {len(done.lost)} lost"
        )
    if done.notices:
        raise typer.Exit(FOUND)


def captures_sizes(
    since: Annotated[
        str | None, typer.Option("--since", help="Leave out what is from before this day.")
    ] = None,
    until: Annotated[str | None, typer.Option("--until", help="Leave out what is from this day on.")] = None,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Measure every source's bytes a day and a year: as kept, as served, and after decoding."""
    from riffle import captures
    from riffle.common import times

    with failing():
        found = captures.sizes(when(since), when(until), root=data_dir)
    if json_:
        document(
            [
                {
                    "source": size.source,
                    "since": size.since,
                    "until": size.until,
                    "days": round(size.days, 2),
                    "captures": size.captures,
                    "answers": size.answers,
                    "kept": size.kept,
                    "served": size.served,
                    "decoded": size.decoded,
                    "kept_a_day": round(size.a_day(size.kept)),
                    "served_a_day": round(size.a_day(size.served)),
                    "decoded_a_day": round(size.a_day(size.decoded)),
                    "served_a_year": round(size.a_year(size.served)),
                    "decoded_a_year": round(size.a_year(size.decoded)),
                }
                for size in found
            ]
        )
        return
    sizes = ("Kept a day", "As served a day", "Decoded a day", "As served a year", "Decoded a year")
    head = ("Source", "Days", *sizes)
    rows = [
        (
            size.source,
            f"{size.days:.1f}",
            *(f"{round(size.a_day(count)):,}" for count in (size.kept, size.served, size.decoded)),
            *(f"{round(size.a_year(count)):,}" for count in (size.served, size.decoded)),
        )
        for size in found
    ]
    _echo("| " + " | ".join(head) + " |")
    _echo("|" + "|".join(" --- " if i == 0 else " ---: " for i in range(len(head))) + "|")
    for row in rows:
        _echo("| " + " | ".join(row) + " |")
    if found:
        first, last = min(size.since for size in found), max(size.until for size in found)
        _echo(f"Bytes, measured over the attempts from {times.stamp(first)} to {times.stamp(last)}.")


def register(app: typer.Typer, captures_app: typer.Typer) -> None:
    """Add the ``jobs`` commands to the executable, and two commands to ``captures``."""
    jobs_app = typer.Typer(help="The timer jobs: run, install, status, and backup.", no_args_is_help=True)
    app.add_typer(jobs_app, name="jobs")
    for name, command in (
        ("list", jobs_list),
        ("run", jobs_run),
        ("notify", jobs_notify),
        ("install", jobs_install),
        ("status", jobs_status),
        ("heartbeat", jobs_heartbeat),
        ("snapshot", jobs_snapshot),
        ("backup", jobs_backup),
        ("snapshots", jobs_snapshots),
        ("restore", jobs_restore),
        ("drill", jobs_drill),
    ):
        jobs_app.command(name)(command)
    captures_app.command("reconcile")(captures_reconcile)
    captures_app.command("sizes")(captures_sizes)
