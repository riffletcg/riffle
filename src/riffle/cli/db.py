"""riffle db: start, migrate, check, back up, and restore the Postgres database."""

from pathlib import Path
from typing import TYPE_CHECKING, NoReturn

import typer

from riffle import config, times
from riffle.cli import _common as common
from riffle.cli._contract import FOUND, USAGE, Json, _echo, document, fail
from riffle.ops import database as workflow

if TYPE_CHECKING:
    from sqlalchemy import Engine


def _db_engine() -> "Engine":
    """Return the engine, or end the command saying why the database URL is unusable."""
    from riffle import db

    try:
        return db.engine()
    except db.BadURL as e:
        fail(str(e))


def _unreachable(url: str, e: Exception) -> NoReturn:
    """End the command saying the database can't be reached, and how to start it."""
    fail(f"{workflow.cant_reach(url, e)}; start it with: riffle db up")


def _revisions(eng: "Engine") -> tuple[str | None, str]:
    """Return the database's schema revision (none if empty) and the newest there is."""
    from riffle.db import migrate

    return migrate.current(eng), migrate.head()


def _schema(current: str | None, head: str) -> str:
    """Return the schema revision as db status says it."""
    if current == head:
        return f"schema     {current} (head)"
    have = f"{current}, head is {head}" if current else f"empty, head is {head}"
    return f"schema     {have} — run: riffle db upgrade"


def db_up() -> None:
    """Start the local Postgres (Docker Compose) and wait until it's healthy."""
    from riffle.db import compose

    try:
        code = compose.up()
    except FileNotFoundError as e:
        fail(str(e))
    raise typer.Exit(code)


def db_upgrade() -> None:
    """Apply every migration the database doesn't have yet."""
    from sqlalchemy.exc import OperationalError

    from riffle.db import migrate

    eng = _db_engine()
    try:
        before = migrate.current(eng)
        migrate.upgrade(eng)
        after = migrate.current(eng)
    except OperationalError as e:
        _unreachable(eng.url.render_as_string(hide_password=False), e)
    if before == after:
        typer.echo(f"schema     {after} (head), nothing to apply")
    else:
        typer.echo(f"schema     {before or 'empty'} → {after} (head)")


def db_status(json_: Json = False) -> None:
    """Show the server, the schema revision, and whether migrations are pending.

    Exits 1 when the database can't be reached, and 3 when it isn't current.
    """
    from sqlalchemy import text
    from sqlalchemy.exc import OperationalError

    from riffle import db

    eng = _db_engine()
    url = eng.url.render_as_string(hide_password=False)
    if not json_:
        typer.echo(f"database   {db.display(url)}")
    try:
        with eng.connect() as conn:
            version = str(
                conn.execute(text("SHOW server_version")).scalar_one()
            ).split()[0]
        revision, head = _revisions(eng)
    except OperationalError as e:
        _unreachable(url, e)
    if json_:
        document(
            {
                "database": db.display(url),
                "server": f"PostgreSQL {version}",
                "revision": revision,
                "head": head,
                "current": revision == head,
            }
        )
    else:
        typer.echo(f"server     PostgreSQL {version}")
        typer.echo(_schema(revision, head))
    if revision != head:
        raise typer.Exit(FOUND)


def db_backup() -> None:
    """Dump the database beside the data and read the dump back whole.

    A week of dumps is kept.
    """
    with common._run("riffle db backup") as tracker:
        workflow.backup(tracker, config.load().database_url)


def db_restore(
    dump: Path = typer.Argument(
        ..., exists=True, dir_okay=False, help="A dump riffle db backup made."
    ),
    yes: bool = typer.Option(
        False, "--yes", help="Replace the database without asking."
    ),
) -> None:
    """Replace everything in the database with a dump, in one transaction.

    If any part fails, none of it takes effect.
    """
    from sqlalchemy.exc import OperationalError

    from riffle import db
    from riffle.db import backup

    url = config.load().database_url
    if not yes:
        if not common._interactive():
            fail(
                "riffle db restore replaces the database: run it at a terminal to be "
                "asked first, or add --yes",
                USAGE,
            )
        at = backup.made(dump)
        made = f" (made {times.shown(at)})" if at else ""
        typer.confirm(
            f"Replace everything in {_shown(url)} with {dump.name}{made}?", abort=True
        )

    def restore() -> bool:
        backup.restore(url, dump)
        return True

    with common._run(f"riffle db restore {dump.name}") as tracker:
        step = tracker.step("database restore")
        if workflow.in_step(step, url, "not restored", restore):
            step.ok(f"{dump.name} into {db.display(url)}")
            try:
                said = _schema(*_revisions(db.engine(url)))
            except OperationalError as e:
                # Restored all the same.
                said = f"schema     unknown: {workflow.cant_reach(url, e)}"
            _echo(said)


def _shown(url: str) -> str:
    """Return the URL for a question, with any password masked.

    A URL that can't be read isn't shown.
    """
    from sqlalchemy.exc import ArgumentError

    from riffle import db

    try:
        return db.display(url)
    except ArgumentError:
        return "the database database_url names"
