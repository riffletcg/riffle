"""riffle schedule: the earlier system's jobs, by launchd on macOS and systemd on Linux.

The platform's riffle jobs install replaces them as riffle cutover moves each source.
"""

from datetime import datetime, timedelta
from pathlib import Path
from typing import TYPE_CHECKING, Any

import typer
from typer.core import TyperGroup

from riffle import times
from riffle.cli._contract import USAGE, Json, document, fail
from riffle.common.words import count

if TYPE_CHECKING:
    from riffle.ops import status


class Scheduled(TyperGroup):
    """The schedule commands.

    Where there's no scheduler, they stop before reading their arguments.
    """

    def parse_args(self, ctx: Any, args: list[str]) -> list[str]:
        """Refuse where there's no scheduler, so a wrong argument still hears why.

        Help is always given.
        """
        if not ctx.resilient_parsing and not any(
            arg in ctx.help_option_names for arg in args
        ):
            _scheduler()
        return super().parse_args(ctx, args)


def _scheduler() -> None:
    """Stop a schedule command where there's no scheduler, before it writes anything."""
    from riffle.ops import schedule as sched

    if not sched.supported():
        fail(sched.unsupported(), USAGE)


def _installed(path: Path) -> None:
    """Say, on Linux, which timer an install command enabled."""
    from riffle.ops import schedule as sched

    if sched.backend() == "systemd":
        typer.echo(f"systemd timer {path.name} enabled")


def _lingering() -> None:
    """Say, on Linux, that the user's timers would stop at logout.

    Say nothing when they won't, or when that can't be told.
    """
    import getpass

    from riffle.ops import schedule as sched
    from riffle.ops.schedule import systemd

    if sched.backend() == "systemd" and systemd.lingering() is False:
        typer.echo(
            "jobs stop when you log out; to keep them: sudo loginctl enable-linger "
            f"{getpass.getuser()}"
        )


def _remove(job: Any) -> bool:
    """Remove a job, or end the command saying why the scheduler wouldn't let it go."""
    from riffle.ops import schedule as sched

    try:
        return sched.remove(job=job)
    except RuntimeError as e:
        fail(str(e), USAGE)


def _ran(st: Any) -> str:
    """Return how the job's last run went: launchd counts runs, systemd doesn't."""
    from riffle.ops import schedule as sched

    ended = f"last exit {st.last_exit or '—'}   state {st.state or '—'}"
    return (
        f"  {ended}"
        if sched.backend() == "systemd"
        else f"  runs       {st.runs or '0'}   {ended}"
    )


def _where(job: Any) -> str:
    """Return the line naming the job's file: its plist, or on Linux its timer."""
    from riffle.ops import schedule as sched

    if sched.backend() == "systemd":
        from riffle.ops.schedule import systemd

        return f"  units      {systemd.unit_paths(job)[0]}"
    return f"  plist      {sched.plist_path(job)}"


def _show_schedule() -> None:
    """Print every job: the daily sync, the trickle, and each store's watch."""
    from riffle.ops import schedule as sched

    _show_sync()
    typer.echo()
    _show_every(sched.TRICKLE, "trickle", "riffle schedule trickle")
    for job in _watch_jobs():
        typer.echo()
        _show_every(job, f"{job.args[-1]} watch", "riffle schedule watch")


def _watch_jobs() -> list[Any]:
    """Return each store's watch job."""
    from riffle.ops import schedule as sched
    from riffle.watch import watching

    return [sched.watch_job(store) for store in watching.STORES]


def _show_every(job: Any, what: str, start: str) -> None:
    """Print a job run every few minutes: whether it's loaded, and how its runs went."""
    from riffle.ops import status

    found = status.scheduled(job, times.now())
    st = found.status
    if st is None:
        typer.echo(f"{job.label}\n  loaded     unknown ({found.unasked})")
        return
    if not st.installed and not st.loaded:
        typer.echo(f"no {what} job — start one with: {start}")
        return
    first, after, log = _show_runs(found)
    typer.echo(job.label)
    typer.echo(
        f"  every      {(job.interval or 0) // 60} minutes: riffle {' '.join(job.args)}"
    )
    for line in first:
        typer.echo(line)
    typer.echo(f"  loaded     {'yes' if st.loaded else 'NO — reload with: ' + start}")
    if st.loaded:
        typer.echo(_ran(st))
    for line in after:
        typer.echo(line)
    typer.echo(log)
    typer.echo(_where(job))


def _show_runs(found: "status.Scheduled") -> tuple[list[str], list[str], str]:
    """Return what a job's log says (riffle.ops.joblogs).

    That is the lines before and after its state, and its log line.

    Before: its newest run and how it ended, and for a job run every few minutes when
    the next is due. After: the run it's failing on, until a run passes, and the steps
    that failed in the last 24 hours. launchd's own count starts again at each reload,
    so its last exit can be 0 the morning after ten failed runs.
    """
    from riffle.ops import joblogs

    newest, run, n = found.newest, found.failing, found.in_a_row
    if found.unread:
        return [], [], f"  log        {found.log}: {found.unread}"
    if newest is None:
        return ["  last run   none in the log"], [], f"  log        {found.log}"
    ended = (
        "exit unknown"
        if newest.exit is None
        else f"exited {newest.exit} after {newest.took}"
    )
    first = [f"  last run   {_when(newest.started)}: {ended}"]
    if found.job.interval:
        first.append(
            "  next run   about "
            f"{_when(newest.started + timedelta(seconds=found.job.interval))}"
        )
    after = []
    if run is not None:
        which = (
            f"the {joblogs.nth(n)} run in a row, the last" if n > 1 else "the last run,"
        )
        after.append(
            f"  failing    {which} {_when(run.started)}"
            + (f": {run.last}" if run.last else "")
        )
    if found.failed:
        at, what = found.failed[-1]
        after.append(
            f"  failed     {count(len(found.failed), 'step')} in the last 24 h, the "
            f"last {_when(at)}: {what}"
        )
    return first, after, f"  log        {found.log}"


def _when(t: datetime) -> str:
    """Return a time as schedule show prints it: this machine's.

    The machine's scheduler runs the jobs by it.
    """
    return times.local(t, "%a %Y-%m-%d %H:%M")


def _show_sync() -> None:
    """Print the daily sync job: its times and its next run.

    Also print whether it's loaded and how its runs went.
    """
    from riffle.ops import schedule as sched
    from riffle.ops import status

    found = status.scheduled(sched.SYNC, times.now())
    st = found.status
    if st is None:
        typer.echo(f"{sched.LABEL}\n  loaded     unknown ({found.unasked})")
        return
    if not st.installed and not st.loaded:
        typer.echo("no schedule — set one with: riffle schedule set 07:00")
        return
    # The scheduler runs the job by this machine's clock.
    now = times.now().astimezone()
    at = ", ".join(sched.fmt(t) for t in st.times) or (
        "(none in the timer)" if sched.backend() == "systemd" else "(none in plist)"
    )
    nxt = sched.next_run(st.times, now.replace(tzinfo=None))
    first, after, log = _show_runs(found)
    typer.echo(f"{sched.LABEL}")
    whose = "this machine's" if sched.backend() == "systemd" else "the Mac's"
    typer.echo(f"  times      {at}  (24-hour, daily, {whose} time: {now.tzname()})")
    for line in first:
        typer.echo(line)
    typer.echo(f"  next run   {_when(nxt.astimezone())}" if nxt else "  next run   —")
    reload = "riffle schedule set " + " ".join(sched.fmt(t) for t in st.times)
    typer.echo(f"  loaded     {'yes' if st.loaded else 'NO — reload with: ' + reload}")
    if st.loaded:
        typer.echo(_ran(st))
    for line in after:
        typer.echo(line)
    typer.echo(log)
    typer.echo(_where(sched.SYNC))


def schedule_main(ctx: typer.Context) -> None:
    """Show every job: its times, next run, and last result."""
    if ctx.invoked_subcommand is None:
        _show_schedule()


def schedule_show(json: Json = False) -> None:
    """Show each job's times, next run, if it's loaded, and how its last run went."""
    if json:
        from riffle.ops import schedule as sched
        from riffle.ops import status

        now = times.now()
        document(
            [
                status.scheduled(job, now)
                for job in (sched.SYNC, sched.TRICKLE, *_watch_jobs())
            ]
        )
    else:
        _show_schedule()


def schedule_set(
    times: list[str] = typer.Argument(
        ..., help="The times of day, 24-hour HH:MM, such as 07:00 19:30."
    ),
) -> None:
    """Run riffle sync daily at these times, in place of any schedule there is."""
    from riffle.ops import schedule as sched

    try:
        parsed = sched.parse_times(times)
    except ValueError as e:
        raise typer.BadParameter(str(e)) from e
    try:
        _installed(sched.install(parsed))
    except RuntimeError as e:
        fail(str(e), USAGE)
    _lingering()
    _show_schedule()


def schedule_remove() -> None:
    """Unload and delete the daily sync job."""
    from riffle.ops import schedule as sched

    typer.echo(
        f"removed {sched.LABEL}" if _remove(sched.SYNC) else "no schedule to remove"
    )


def schedule_trickle(
    remove: bool = typer.Option(
        False, "--remove", help="Unload and delete the trickle job instead."
    ),
) -> None:
    """Run riffle mtgo trickle every 10 minutes, replacing any trickle job there is."""
    from riffle.ops import schedule as sched

    if remove:
        removed = _remove(sched.TRICKLE)
        typer.echo(
            f"removed {sched.TRICKLE.label}" if removed else "no trickle job to remove"
        )
        return
    try:
        _installed(sched.install([], job=sched.TRICKLE))
    except RuntimeError as e:
        fail(str(e), USAGE)
    _lingering()
    _show_every(sched.TRICKLE, "trickle", "riffle schedule trickle")


def schedule_watch(
    remove: bool = typer.Option(
        False, "--remove", help="Unload and delete the watch jobs instead."
    ),
) -> None:
    """Run riffle watch STORE every 5 minutes for each store, replacing any watch jobs.

    Each store is its own job, so a long fetch holds up only its own store.
    """
    from riffle.ops import schedule as sched

    jobs = _watch_jobs()
    if remove:
        for job in jobs:
            typer.echo(
                f"removed {job.label}" if _remove(job) else f"no {job.label} to remove"
            )
        return
    try:
        for job in jobs:
            _installed(sched.install([], job=job))
    except RuntimeError as e:
        fail(str(e), USAGE)
    _lingering()
    for n, job in enumerate(jobs):
        if n:
            typer.echo()
        _show_every(job, f"{job.args[-1]} watch", "riffle schedule watch")
