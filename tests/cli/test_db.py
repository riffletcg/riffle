"""riffle db: start, migrate, and check the database, under the CLI contract."""

import pytest

from riffle import config, db
from riffle.db import compose, migrate
from tests.cli.conftest import document, lines


@pytest.fixture
def test_database(pg_engine) -> str:
    """The config naming the test database at its migrations' head; returns its URL."""
    url = pg_engine.url.render_as_string(hide_password=False)
    config.config_path().write_text(f'database_url = "{url}"\n', encoding="utf-8")
    return url


def test_status_and_upgrade_name_the_schema_and_its_head(test_database):
    said = document("db", "status")

    assert said == {
        "database": db.display(test_database),
        "server": said["server"],
        "revision": migrate.head(),
        "head": migrate.head(),
        "current": True,
    }
    assert said["server"].startswith("PostgreSQL ")
    assert lines("db", "upgrade") == [
        f"schema     {migrate.head()} (head), nothing to apply"
    ]


def test_up_exits_with_compose_s_code_and_says_in_one_line_when_docker_is_missing(
    monkeypatch,
):
    monkeypatch.setattr(compose, "up", lambda: 0)
    assert lines("db", "up") == []

    def missing() -> int:
        raise FileNotFoundError("docker isn't on PATH")

    monkeypatch.setattr(compose, "up", missing)
    assert lines("db", "up", code=1) == ["docker isn't on PATH"]


def test_a_database_that_cannot_be_reached_says_how_to_start_it():
    said = lines("db", "upgrade", code=1)

    assert len(said) == 1 and said[0].endswith("start it with: riffle db up")
