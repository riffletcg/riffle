"""Run riffle the way the command-line tests do, and write the deck notes they read."""

import json
from collections.abc import Callable, Iterable
from pathlib import Path
from typing import Any

import pytest
from typer.testing import Result

from tests.conftest import invoke


def riffle(*args: object, **kwargs: Any) -> Result:
    """Run riffle with these arguments as text; the keywords are CliRunner.invoke's."""
    return invoke(*map(str, args), **kwargs)


def lines(*args: object, code: int = 0) -> list[str]:
    """Return the lines riffle prints for these arguments, once it exits with `code`."""
    result = riffle(*args)
    assert result.exit_code == code, result.output
    return result.output.splitlines()


def document(*args: object, code: int = 0) -> Any:
    """Return the one JSON document riffle prints for these arguments with --json."""
    result = riffle(*args, "--json")
    assert result.exit_code == code, result.output
    return json.loads(result.output)


def write_decks(mtg: Path, notes: Iterable[dict], text: Callable[[dict], str]) -> None:
    """Write each deck note, a dict naming its folder and slug, under mtg/.

    `text` gives its words.
    """
    for note in notes:
        path = mtg / note["folder"] / f"{note['slug']}.md"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text(note), encoding="utf-8")


@pytest.fixture(autouse=True)
def own_telemetry(monkeypatch):
    """Keep a command from setting the process's one tracer provider.

    No later test could undo it.
    """
    monkeypatch.setattr(
        "opentelemetry.trace.set_tracer_provider", lambda _provider: None
    )
