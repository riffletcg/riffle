"""riffle captures: collect, read what is kept, check it, and bring earlier data in."""

import sys
from datetime import date, timedelta
from pathlib import Path
from typing import TYPE_CHECKING, Annotated

import typer

from riffle.cli._contract import (
    FAILED,
    FOUND,
    DataDir,
    Json,
    Out,
    _echo,
    document,
    fail,
    when,
    write,
)

if TYPE_CHECKING:
    from riffle.captures import Ingested
    from riffle.sources.definition import Definition

Source = Annotated[
    str, typer.Argument(help="The source, by the name of its definition.")
]
Since = Annotated[
    str | None,
    typer.Option("--since", help="Leave out what is from before this day or time."),
]
Until = Annotated[
    str | None,
    typer.Option("--until", help="Leave out what is from this day or time on."),
]


def _defined(source: str) -> "Definition":
    """Return a source's definition, or exit with a usage error naming every source."""
    from riffle import curation
    from riffle.sources import definition

    known = curation.sources()
    if source not in known:
        raise typer.BadParameter(
            f"{source} is not a source; there are {', '.join(sorted(known))}"
        )
    return definition.read(known[source])


Recorded = Annotated[
    Path | None,
    typer.Option(
        "--from",
        help="The folder of recorded exchanges; the config's `exchanges`.",
        file_okay=False,
    ),
]
Day = Annotated[
    str | None, typer.Option("--day", help="The day to read in; yesterday in UTC.")
]


def day_or_yesterday(day: str | None) -> date:
    """Return the day a person typed, or yesterday in UTC when none was."""
    from riffle.common import times

    try:
        return date.fromisoformat(day) if day else times.today() - timedelta(days=1)
    except ValueError as e:
        raise typer.BadParameter(f"{day} is not a day (2026-12-02)") from e


def recorded_folder(folder: Path | None) -> Path | None:
    """Return the folder of recorded exchanges given, or else the config's.

    Return None when neither is set.
    """
    from riffle import config

    return folder or config.load().exchanges


def read_in(
    source: str, folder: Path, which: date, data_dir: Path | None
) -> "Ingested":
    """Read a day of a source's recorded exchanges into the store; return the result."""
    from riffle import captures, exchanges

    described = _defined(source)
    mine = (
        each
        for each in exchanges.read(folder / source)
        if each.body.parent.name == which.isoformat()
    )
    return captures.ingest(described, mine, root=data_dir)


def told(done: "Ingested", which: date) -> None:
    """Say what reading a day in came to, with each body refused on standard error."""
    _echo(
        f"{done.source} {which}: read {done.read}, kept {done.kept} captures and "
        f"{done.attempts} attempts"
    )
    for address in done.unnamed:
        _echo(f"no feed of {done.source}: {address}")
    for body in done.refused:
        _echo(f"refused: {body}", err=True)


def captures_collect(
    source: Source,
    every: Annotated[
        float | None,
        typer.Option(
            "--every",
            help="How many minutes apart this command is run, for the cadence.",
        ),
    ] = None,
    allow: Annotated[
        list[str] | None,
        typer.Option(
            "--allow",
            help="The start of an address to ask whatever robots.txt says of it.",
        ),
    ] = None,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Ask a source for each due feed, and record every attempt and every new answer.

    Exits 1 when an attempt failed.
    """
    from riffle import captures

    described = _defined(source)
    apart = None if every is None else timedelta(minutes=every)
    done = captures.collect(
        described, root=data_dir, every=apart, exceptions=allow or ()
    )
    if json_:
        document(
            {
                "source": done.source,
                "attempts": done.attempts,
                "skipped": done.skipped,
                "notices": done.notices,
            }
        )
    else:
        for attempt in done.attempts:
            _echo(
                f"{attempt.feed}: {attempt.outcome}"
                + (f" ({attempt.detail})" if attempt.detail else "")
            )
        for skipped in done.skipped:
            _echo(f"{skipped.feed}: not asked, {skipped.why}")
        for notice in done.notices:
            _echo(f"note: {notice}")
        _echo(
            f"{source}: {len(done.attempts)} attempts, {len(done.kept)} kept, "
            f"{len(done.failed)} failed"
        )
    if done.failed:
        raise typer.Exit(FAILED)


def captures_list(
    source: Source,
    feed: Annotated[
        str | None, typer.Argument(help="One feed; every feed when not given.")
    ] = None,
    since: Since = None,
    until: Until = None,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """List a source's captures, oldest first by the source's own stamp."""
    from riffle import captures
    from riffle.common import times

    kept = captures.captures(source, feed, when(since), when(until), root=data_dir)
    if json_:
        document(kept)
        return
    for capture in kept:
        _echo(
            f"{times.stamp(capture.stamp)}  {capture.feed}  {capture.kind}  "
            f"{capture.sha256}"
        )


def captures_read(
    source: Source,
    feed: Annotated[str, typer.Argument(help="The feed.")],
    sha256: Annotated[
        str,
        typer.Option(
            "--sha256",
            help="The start of the SHA-256 of the capture to read; the newest.",
        ),
    ] = "",
    out: Out = None,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Write a capture's bytes, checked by its SHA-256, to standard output or a file.

    With --json, describe the capture and write no bytes.
    """
    from riffle import captures

    kept = [
        each
        for each in captures.captures(source, feed, root=data_dir)
        if each.sha256.startswith(sha256)
    ]
    if not kept:
        fail(
            f"no capture of {source} {feed} is kept"
            + (f" with a SHA-256 that starts {sha256}" if sha256 else "")
        )
    if json_:
        document(kept[-1])
        return
    body = captures.read(kept[-1], root=data_dir)
    if out is None:
        sys.stdout.buffer.write(body)
        sys.stdout.buffer.flush()
    else:
        write(out, body)


def captures_attempts(
    source: Source,
    feed: Annotated[
        str | None, typer.Argument(help="One feed; every feed when not given.")
    ] = None,
    since: Since = None,
    until: Until = None,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """List every attempt made on a source, oldest first, whatever it came to."""
    from riffle import captures
    from riffle.common import times

    made = captures.attempts(source, feed, when(since), when(until), root=data_dir)
    if json_:
        document(made)
        return
    for attempt in made:
        said = f"{times.stamp(attempt.started)}  {attempt.feed}  {attempt.outcome}"
        _echo(said + (f"  {attempt.detail}" if attempt.detail else ""))


def captures_add(
    path: Annotated[
        Path, typer.Argument(help="The file to keep.", exists=True, dir_okay=False)
    ],
    source: Annotated[str, typer.Argument(help="What made the file, such as manabox.")],
    feed: Annotated[
        str,
        typer.Option("--feed", help="What the file is, among what that source gives."),
    ] = "collection",
    url: Annotated[
        str | None,
        typer.Option(
            "--url",
            help="Where you downloaded the file from, at one of the source's hosts.",
        ),
    ] = None,
    data_dir: DataDir = None,
) -> None:
    """Keep a file you hand over in your own store; the same bytes are kept once.

    With --url, the file is one you downloaded by hand from the source's own address,
    such as a publisher's rules document, and is kept with that address in the store the
    source's definition names, where a public build reads it.
    """
    from riffle import captures

    done = (
        captures.published(path, _defined(source), feed, url, root=data_dir)
        if url
        else captures.add(path, source, feed, root=data_dir)
    )
    _echo(
        f"{'kept' if done.fresh else 'already kept'} {source} {feed}, sha256 "
        f"{done.capture.sha256}"
    )


def captures_fsck(
    source: Annotated[
        str | None,
        typer.Option("--source", help="Check one source; every source when not given."),
    ] = None,
    repair: Annotated[
        bool,
        typer.Option(
            "--repair", help="Mend what can be mended without losing anything."
        ),
    ] = False,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Check records against their digests, the index against them, and the attempt log.

    Exits 3 when something is wrong and was not repaired.
    """
    from riffle import captures

    report = captures.fsck(root=data_dir, source=source, repair=repair)
    if json_:
        document(
            {
                "files": report.files,
                "records": report.records,
                "captures": report.captures,
                "attempts": report.attempts,
                "findings": report.findings,
                "ok": report.ok,
            }
        )
    else:
        for finding in report.findings:
            _echo(str(finding))
        _echo(
            f"{report.files} record files, {report.records} records, {report.captures} "
            f"captures, {report.attempts} attempts: {len(report.open)} wrong"
        )
    if not report.ok:
        raise typer.Exit(FOUND)


def captures_digest(
    day: Annotated[
        str | None,
        typer.Argument(help="The day to write a digest for; yesterday in UTC."),
    ] = None,
    check: Annotated[
        bool, typer.Option("--check", help="Write nothing; check the digests kept.")
    ] = False,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Write a day's digest of the index, or check every digest against the index.

    A digest is not signed here. Signing it, and having the signature timestamped, needs
    your own sign-in, so it is yours to do: the digest says whether a signature stands
    beside it. Exits 3 when a check finds a digest that no longer matches.
    """
    from riffle.captures import digests

    which = day_or_yesterday(day)
    wrong: list[str] = []
    if check:
        kept, wrong = digests.check(root=data_dir, day=which if day else None)
    else:
        try:
            kept = [digests.write(which, root=data_dir)]
        except ValueError as e:
            fail(str(e))
    described = [
        {
            "day": each.day.isoformat(),
            "path": each.path,
            "journals": len(each.spans),
            "total": each.total,
            "written": each.fresh,
            "signed": each.signed,
            "timestamped": each.timestamped,
        }
        for each in kept
    ]
    if json_:
        document({"digests": described, "wrong": wrong})
    else:
        for each in described:
            signed = "signed" if each["signed"] else "not signed"
            how = "written" if each["written"] else "kept"
            _echo(
                f"{each['day']}: {how}, {each['journals']} journals, total "
                f"{each['total']}, {signed}"
            )
        for line in wrong:
            _echo(line)
    if wrong:
        raise typer.Exit(FOUND)


def captures_ingest(
    source: Source,
    folder: Recorded = None,
    day: Day = None,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Read one day of a source's exchanges into the store.

    The exchanges are those the earlier collectors recorded.

    Each is kept as the exchange that was served, once however often the day is read in.
    Exits 1 when a body is not what the recorder says it wrote.
    """
    which = day_or_yesterday(day)
    recorded = recorded_folder(folder)
    if recorded is None:
        raise typer.BadParameter(
            "no folder of recorded exchanges: give --from, or set `exchanges` in the "
            "config"
        )
    done = read_in(source, recorded, which, data_dir)
    if json_:
        document({"day": which.isoformat()} | vars(done))
    else:
        told(done, which)
    if done.refused:
        raise typer.Exit(FAILED)


def captures_migrate(
    old: Annotated[
        Path,
        typer.Argument(
            help="The earlier data directory. It is only read.",
            exists=True,
            file_okay=False,
        ),
    ],
    listing: Annotated[
        Path | None,
        typer.Option(
            "--listing",
            help="A listing to check it against first, as sha256sum writes.",
            exists=True,
        ),
    ] = None,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Bring the earlier collectors' data directory into the store.

    Say what became of every file.

    Nothing is written while a file has no rule or the directory differs from the
    listing. Exits 3 when that is so, or when a file could not be migrated as its rule
    says.
    """
    from riffle import captures, runs

    try:
        done = captures.migrate(old, runs, root=data_dir, listing=listing)
    except ValueError as e:
        fail(str(e))
    if json_:
        document(vars(done) | {"ok": done.ok})
    else:
        for row in done.rows:
            wrote = (
                f"{row.records} records, {row.attempts} attempts, {row.carried} carried"
            )
            why = f" ({row.why})" if row.why else ""
            held = f"{row.files} files, {row.bytes} bytes, sha256 {row.sha256}"
            _echo(f"{row.rule}: {row.fate}{why}; {held}; {wrote}")
        for path in done.unmatched:
            _echo(f"no rule: {path}")
        if done.listing is not None:
            found = done.listing
            _echo(
                f"listing of {found.files} files: {len(found.missing)} missing, "
                f"{len(found.extra)} extra, {len(found.changed)} changed"
            )
            for word, paths in (
                ("missing", found.missing),
                ("extra", found.extra),
                ("changed", found.changed),
            ):
                for path in paths:
                    _echo(f"  {word}: {path}")
        for problem in done.problems:
            _echo(f"problem: {problem}")
        _echo(
            f"{done.files} files: "
            + ("migrated" if done.written else "nothing written")
        )
    if not done.ok:
        raise typer.Exit(FOUND)


def captures_reconcile(
    folder: Annotated[
        Path | None,
        typer.Option(
            "--from",
            help="A folder that holds the bucket's objects; no remote is used.",
            exists=True,
        ),
    ] = None,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Bring what the second capture kept into the store, each thing once.

    Exits 3 when the two captures differ, a slot was lost, or something has waited two
    days.
    """
    from riffle.cli.jobs import defined_sources, machine_settings
    from riffle.jobs import second, tools

    settings = machine_settings()
    definitions, _covered = defined_sources()
    done = second.reconcile(
        definitions, settings, root=data_dir, folder=folder, runner=tools.run
    )
    if json_:
        document({**vars(done), "notices": done.notices})
    else:
        for waiting in done.waiting:
            _echo(f"waiting: {waiting}")
        for notice in done.notices:
            _echo(f"notice: {notice}")
        _echo(
            f"second capture: {done.read} read; {len(done.imported)} imported, "
            f"{len(done.same)} the same, {len(done.differ)} differ, "
            f"{len(done.reef_only)} this machine's only, {len(done.lost)} lost"
        )
    if done.notices:
        raise typer.Exit(FOUND)


def captures_sizes(
    since: Since = None,
    until: Until = None,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Measure each source's bytes a day and a year: as kept, as served, and decoded."""
    from riffle import captures
    from riffle.common import times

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
    sizes = (
        "Kept a day",
        "As served a day",
        "Decoded a day",
        "As served a year",
        "Decoded a year",
    )
    head = ("Source", "Days", *sizes)
    rows = [
        (
            size.source,
            f"{size.days:.1f}",
            *(
                f"{round(size.a_day(count)):,}"
                for count in (size.kept, size.served, size.decoded)
            ),
            *(
                f"{round(size.a_year(count)):,}"
                for count in (size.served, size.decoded)
            ),
        )
        for size in found
    ]
    _echo("| " + " | ".join(head) + " |")
    _echo(
        "|" + "|".join(" --- " if i == 0 else " ---: " for i in range(len(head))) + "|"
    )
    for row in rows:
        _echo("| " + " | ".join(row) + " |")
    if found:
        first, last = (
            min(size.since for size in found),
            max(size.until for size in found),
        )
        _echo(
            f"Bytes, measured over the attempts from {times.stamp(first)} to "
            f"{times.stamp(last)}."
        )
