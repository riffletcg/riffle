"""Schema migrations with Alembic, the scripts shipped inside the package.

No alembic.ini: `riffle db upgrade` builds the configuration here, so it works
from any directory, including the one launchd or systemd starts a job in.
Migrations are written by hand; a test checks that they build what the models
define.
"""

from pathlib import Path

from alembic import command
from alembic.config import Config
from alembic.runtime.migration import MigrationContext
from alembic.script import ScriptDirectory
from sqlalchemy import Connection, Engine

SCRIPTS = Path(__file__).parent / "migrations"


def _config(connection: Connection | None = None) -> Config:
    """Build Alembic's configuration, migrating on connection when one is given."""
    cfg = Config()
    cfg.set_main_option("script_location", str(SCRIPTS))
    if connection is not None:
        # env.py migrates on this connection.
        cfg.attributes["connection"] = connection
    return cfg


def scripts() -> ScriptDirectory:
    """Return the migration scripts shipped in the package."""
    return ScriptDirectory.from_config(_config())


def head() -> str:
    """Return the newest revision.

    Raises:
        RuntimeError: There isn't exactly one: migrations form a line.
    """
    heads = scripts().get_heads()
    if len(heads) != 1:
        raise RuntimeError(
            f"migrations should have one head, found {len(heads)}: {', '.join(heads)}"
        )
    return heads[0]


def revision(conn: Connection) -> str | None:
    """Return the revision conn's database is on, or None before the first migration."""
    return MigrationContext.configure(conn).get_current_revision()


def behind(conn: Connection) -> str | None:
    """Say why conn's database isn't ready for use; None if it is.

    It isn't ready when its schema is behind the code's.
    """
    have, want = revision(conn), head()
    return (
        None
        if have == want
        else f"schema {have or 'empty'}, head is {want} — run: riffle db upgrade"
    )


def current(engine: Engine) -> str | None:
    """Return the engine's database revision, or None before the first migration."""
    with engine.connect() as conn:
        return revision(conn)


def upgrade(engine: Engine, revision: str = "head") -> None:
    """Migrate forward in one transaction: a failure leaves the schema as it was."""
    with engine.begin() as conn:
        command.upgrade(_config(conn), revision)


def downgrade(engine: Engine, revision: str) -> None:
    """Migrate back to revision, all in one transaction.

    A failure leaves the schema as it was.
    """
    with engine.begin() as conn:
        command.downgrade(_config(conn), revision)
