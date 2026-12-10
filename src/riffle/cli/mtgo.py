"""The earlier system's MTGO commands.

They cover the trickle that collects decklists, and the metagame they make.
"""

from dataclasses import asdict
from datetime import timedelta
from typing import Annotated

import typer

import riffle.ingest.mtgo.pages as ingest_mtgo_pages
import riffle.ingest.mtgo.storage as ingest_mtgo_storage
import riffle.ingest.mtgo.trickle as ingest_mtgo_trickle
import riffle.models.metagame as models_metagame
from riffle import times
from riffle.cli import _common as common
from riffle.cli._contract import FOUND, Json, Out, _echo, document, fail, one_of, write
from riffle.ops import ingest as workflow
from riffle.progress import failure

EVERY = "all"
BOARDS = ("all", "main", "side")

Kinds = Annotated[
    list[str] | None,
    typer.Option(
        "--kind",
        "-k",
        help="Only events of this kind; repeat for more.",
        **one_of(ingest_mtgo_pages.KINDS),
    ),
]
Formats = Annotated[
    list[str],
    typer.Option(
        "--format",
        "-f",
        help="Only events of this format, or all; repeat for more.",
        **one_of((*ingest_mtgo_pages.FORMATS, EVERY), case_sensitive=False),
    ),
]
Days = Annotated[
    int,
    typer.Option("--days", "-d", min=1, help="Read the events of this many days back."),
]


def _events(
    fmt: list[str], days: int, kind: list[str] | None
) -> list[models_metagame.Event]:
    """Return the stored events asked for, or end saying none are and what to run."""
    wanted = None if EVERY in fmt else fmt
    events = ingest_mtgo_storage.load(
        wanted, times.today() - timedelta(days=days), kind or None
    )
    if not events:
        fail(
            f"no stored {'/'.join(fmt)} events in the last {days} days — see what's "
            "owed: riffle mtgo status"
        )
    return events


def mtgo_trickle() -> None:
    """Run the trickle once: at most one index page, then owed events.

    It asks for as many events as the pace allows.

    The owed events go a page that failed at one of the last two runs first, then those
    never asked for, then the other retries. The job (riffle schedule trickle) runs this
    every 10 minutes. The platform's riffle captures collect mtgo replaces it once
    riffle cutover moves MTGO.
    """
    # Report inside: a failed step exits 1 on leaving.
    with (
        common._tracked("riffle mtgo trickle") as tracker,
        workflow.job(ingest_mtgo_trickle.SOURCE, tracker, "mtgo.com") as asked,
    ):
        if asked:
            res = ingest_mtgo_trickle.run_trickle(tracker=tracker)
            if res.busy:
                _echo("another trickle run is in progress; nothing asked")
            else:
                _kept(res)
                _asked(res)


def _kept(res: ingest_mtgo_trickle.TrickleResult) -> None:
    """Say what a trickle run did to what is kept.

    That is the pages set aside, the events moved, and the months forgotten.
    """
    from riffle import trickle

    if res.set_aside:
        pages = "page" if len(res.set_aside) == 1 else "pages"
        kept = trickle.set_aside_path(ingest_mtgo_trickle.SOURCE).name
        _echo(
            f"set aside {len(res.set_aside)} owed {pages} whose name holds no real "
            f"date: {', '.join(res.set_aside)} (kept in {kept})"
        )
    if res.carried:
        _echo(
            f"{res.carried} events from {ingest_mtgo_trickle.misses_path().name} moved "
            "to the owed list"
        )
    if res.moved:
        _echo(f"moved {res.moved} stored events into mtgo/<year>/<month>/")
    if res.forgotten:
        months = "month" if len(res.forgotten) == 1 else "months"
        listed, n = ", ".join(res.forgotten), len(res.forgotten)
        _echo(
            f"forgot {n} {months} saved as listing no events: {listed}; each is read "
            "again"
        )
    if res.undated:
        names = "name" if len(res.undated) == 1 else "names"
        listed = ", ".join(res.undated)
        _echo(
            f"the {res.index} index lists {len(res.undated)} {names} with no real "
            f"date: {listed}"
        )


def _asked(res: ingest_mtgo_trickle.TrickleResult) -> None:
    """Say what a trickle run asked mtgo.com for, what came back, and what is owed."""
    if res.paused_until:
        _echo(
            f"paused until {times.shown(res.paused_until)}: "
            f"{res.why or 'mtgo.com asked'}; nothing asked"
        )
    elif not res.budget:
        _echo("the last 15 minutes hold as many requests as allowed; nothing asked")
    retried = f" ({res.retried} on a retry)" if res.retried else ""
    young = f", {res.waiting} too new to ask" if res.waiting else ""
    _echo(
        f"{len(res.fetched)} new events{retried} · {len(res.missed)} missed · "
        f"{res.owed} owed, {res.due} due{young} · {res.level} pages a run"
    )
    if res.pending:
        _echo(f"{len(res.pending)} not published yet: {', '.join(res.pending)}")
    now = times.now()
    for slug, outcome, when in res.missed:
        _echo(
            f"  {slug}: {outcome}, still owed; "
            f"{ingest_mtgo_trickle.next_try(now, when)}"
        )
    if res.throttled and res.resume:
        _echo(f"paused until {times.shown(res.resume)}: {res.throttled}")
    if res.raised:
        _echo(f"every answer whole: up to {res.level} pages a run")
    if res.stopped:
        _echo(f"stopped early: {res.stopped}")
    for slug, err in res.broken:
        _echo(f"  ! {slug}: its lists wouldn't parse: {err}", err=True)
    for slug, e in res.undue:
        _echo(f"  ! {slug}: can't say when it's due: {failure(e)}; skipped", err=True)


def mtgo_status(json: Json = False) -> None:
    """Show the trickle's pace, pause, recent requests, and what's owed.

    Also show how far back the indexes are read.
    """
    from collections import Counter

    from riffle import trickle

    st = ingest_mtgo_trickle.status()
    if json:
        document(st)
        return
    pace = f"pace       {st.pace.level} pages a run"
    if st.pace.level < trickle.LEVELS[-1]:
        pace += ", one more after each run whose every answer is whole"
    else:
        pace += ", as many as the ceiling allows"
    typer.echo(pace)
    if st.paused_until:
        typer.echo(
            f"paused     until {times.shown(st.paused_until)}: "
            f"{st.pace.why or 'mtgo.com asked'}"
        )
    else:
        typer.echo("paused     no")
    typer.echo(
        f"requests   {len(st.window)} in the last 15 minutes (at most "
        f"{trickle.CEILING})"
    )
    verdicts = ", ".join(
        f"{n} {v}" for v, n in Counter(r.verdict for r in st.day).most_common()
    )
    typer.echo(
        f"           {len(st.day)} in the last 24 "
        f"hours{': ' + verdicts if verdicts else ''}"
    )
    retries = sorted(
        (s for s, o in st.owed.items() if o.last_try is not None),
        key=lambda s: (st.owed[s].day, s),
        reverse=True,
    )
    never = len(st.owed) - len(retries)
    typer.echo(
        f"owed       {len(st.owed)} events: {never} never asked, {len(retries)} to "
        "retry"
    )
    if st.ages:
        ages = ", ".join(
            f"{kind} {hours:.1f} h" for kind, hours in sorted(st.ages.items())
        )
        typer.echo(
            f"too new    {st.waiting}, each kind asked from the age it first came back "
            f"whole: {ages}"
        )
    months = sorted(Counter(o.day[:7] for o in st.owed.values()).items(), reverse=True)
    for month, n in months[:12]:
        typer.echo(f"           {month}  {n}")
    if len(months) > 12:
        typer.echo(f"           older    {sum(n for _, n in months[12:])}")
    _retries(st, retries)
    _indexes(st)
    typer.echo(f"log        {trickle.RequestLog(ingest_mtgo_trickle.SOURCE).path}")


def _retries(st: ingest_mtgo_trickle.TrickleStatus, retries: list[str]) -> None:
    """Print the ten newest owed events to retry, each with when it's next asked for."""
    width = max((len(s) for s in retries[:10]), default=0)
    for n, slug in enumerate(retries[:10]):
        o = st.owed[slug]
        asked = "once" if o.asks == 1 else f"{o.asks} times"
        try:
            at = o.retry_at()
            when = f"next try {times.shown(at)}" if at and at > st.at else "due now"
        except ValueError:
            when = "its date isn't a day; the next run sets it aside"
        typer.echo(
            f"{'retries' if n == 0 else '':<11}{slug:<{width}}  {o.last}, asked "
            f"{asked}, {when}"
        )
    if len(retries) > 10:
        typer.echo(f"           and {len(retries) - 10} more")


def _indexes(st: ingest_mtgo_trickle.TrickleStatus) -> None:
    """Print how far back the monthly indexes are read, and each month not read yet."""
    read = sorted(st.months)
    if read:
        sweep = "the sweep is done" if st.sweep_done else "still going back"
        typer.echo(f"indexes    read back to {read[0]}, {sweep}")
        for key, miss, days, when in ingest_mtgo_trickle.unread_months(
            st.months, st.at
        ):
            asked = "once" if miss.asks == 1 else f"{miss.asks} times"
            empty = (
                f", believed empty on {days} {'day' if days == 1 else 'days'}"
                if days
                else ""
            )
            typer.echo(
                f"           {key}  not read yet: {miss.last}, asked {asked}{empty}; "
                f"{when}"
            )
        undated = [s for m in st.months.values() for s in m.get("undated", ())]
        if undated:
            listed = ", ".join(undated)
            typer.echo(
                f"           {len(undated)} listed with no real date, not taken as "
                f"events: {listed}"
            )
    else:
        typer.echo("indexes    none read yet")


def mtgo_forget(
    slug: str = typer.Argument(
        ..., help="An owed event's slug, as mtgo-owed.json lists it."
    ),
) -> None:
    """Drop an event from the owed list, so the trickle stops asking for it."""
    try:
        dropped = ingest_mtgo_trickle.forget(slug)
    except RuntimeError as e:
        fail(str(e))
    if not dropped:
        fail(f"{slug} isn't owed", FOUND)
    typer.echo(f"forgot {slug}")


def meta_cards(
    fmt: Formats = ["modern"],  # noqa: B006
    days: Days = 14,
    kind: Kinds = None,
    board: str = typer.Option(
        "all", help="Count the main deck, the sideboard, or both.", **one_of(BOARDS)
    ),
    top: int = typer.Option(40, min=0, help="Rows to show; 0 for all."),
    json_: Json = False,
) -> None:
    """List the most-played cards: deck share, average copies, and main against side.

    The platform's riffle analysis run metagame replaces it once riffle cutover moves
    it.
    """
    from riffle.analysis import metagame

    events = _events(fmt, days, kind)
    n = sum(len(e.decks) for e in events)
    distinct = len({d.fingerprint for e in events for d in e.decks})
    stats = metagame.card_stats(events, board)[: top or None]
    if json_:
        document(
            {
                "decks": n,
                "lists": distinct,
                "events": len(events),
                "cards": [{**asdict(s), "share": s.share(n)} for s in stats],
            }
        )
        return
    typer.echo(f"{n} decks ({distinct} distinct lists) from {len(events)} events\n")
    typer.echo(f"{'decks':>6} {'share':>6} {'avg':>4}  {'main':>4} {'side':>4}  card")
    for s in stats:
        typer.echo(
            f"{s.decks:>6} {s.share(n):>6.0%} {s.avg:>4.1f}  {s.main_decks:>4} "
            f"{s.side_decks:>4}  {s.name}"
        )


def meta_decks(
    fmt: Formats = ["modern"],  # noqa: B006
    days: Days = 14,
    kind: Kinds = None,
    card: str = typer.Option(
        None, "--card", "-c", help="Only decks playing this card."
    ),
    player: str = typer.Option(
        None, "--player", "-p", help="Only this player's decks."
    ),
    json_: Json = False,
) -> None:
    """List the stored decks; riffle meta show EVENT PLAYER prints one.

    The six-character column is the list's fingerprint: equal values are the same 75.
    The platform's riffle lists show replaces it once riffle cutover moves it.
    """
    from riffle.analysis import metagame

    found = metagame.find_decks(_events(fmt, days, kind), card, player)
    if json_:
        document(
            [
                {
                    "event": e.slug,
                    "date": e.date,
                    "kind": e.kind,
                    "player": d.player,
                    "record": d.record,
                    "rank": d.rank,
                    "fingerprint": d.fingerprint,
                }
                for e, d in found
            ]
        )
        return
    for e, d in found:
        place = d.record or (f"#{d.rank}" if d.rank else "")
        typer.echo(
            f"{e.date}  {e.kind:<10} {place:>5}  {d.fingerprint[:6]}  {d.player:<20} "
            f"{e.slug}"
        )


def _stored(event: str) -> models_metagame.Event:
    """Return a stored event, or end saying it isn't kept or can't be read."""
    import json

    path = ingest_mtgo_storage.stored_path(event)
    if not path.exists():
        raise typer.BadParameter(
            f"no stored event {event} — see what's still owed: riffle mtgo status"
        )
    try:
        return models_metagame.Event.from_dict(
            json.loads(path.read_text(encoding="utf-8"))
        )
    except (OSError, ValueError, KeyError, TypeError) as e:
        fail(
            f"{path} can't be read as a stored event ({type(e).__name__}: {e}); fetch "
            "it again or delete it"
        )


def meta_show(
    event: str = typer.Argument(
        ..., help="The event's slug, as riffle meta decks lists it."
    ),
    player: str = typer.Argument(
        ..., help="The player, as riffle meta decks lists them, in any case."
    ),
    out: Out = None,
) -> None:
    """Print one stored decklist in MTGO's .txt form, which riffle own can read.

    The platform's riffle lists show replaces it once riffle cutover moves it.
    """
    deck = next(
        (d for d in _stored(event).decks if d.player.lower() == player.lower()), None
    )
    if deck is None:
        raise typer.BadParameter(f"{player} has no list in {event}")
    if out:
        write(out, deck.to_text())
        typer.echo(f"wrote {out}")
    else:
        typer.echo(deck.to_text(), nl=False)
