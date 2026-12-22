"""The git hooks in .githooks: pre-commit runs ruff.

Pre-push runs the Python platform's CI checks when the branch needs them.
"""

import os
import re
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
HOOKS = ROOT / ".githooks"
PLATFORM = ("lint", "test-linux")
"""The CI jobs that check the Python platform on Linux.

Linux is the one runner with the database tests."""


def platform_commands() -> list[str]:
    """Return every one-line uv command the platform's CI runs, in order, once each.

    The runs without coverage are left out: they run the coverage run's tests.
    """
    workflow = (ROOT / ".github" / "workflows" / "ci.yml").read_text()
    jobs = re.split(
        r"^  ([\w-]+):\s*$", workflow.split("\njobs:\n", 1)[1], flags=re.MULTILINE
    )
    steps = dict(zip(jobs[1::2], jobs[2::2], strict=True))
    found = [
        command
        for job in PLATFORM
        for command in re.findall(r"^\s*(?:- )?run: (uv .+)$", steps[job], re.MULTILINE)
        if "--no-cov" not in command
    ]
    return list(dict.fromkeys(found))


@pytest.mark.parametrize("hook", ["pre-commit", "pre-push"])
def test_each_hook_is_an_executable_shell_script(hook):
    path = HOOKS / hook
    assert path.read_text().startswith("#!/bin/sh\n")
    assert os.access(path, os.X_OK)


def test_pre_commit_runs_ruff_as_ci_does():
    body = (HOOKS / "pre-commit").read_text()
    assert "uv run ruff check ." in body and "uv run ruff format --check ." in body


def test_pre_push_runs_the_python_platform_s_ci_checks_with_database_tests_required():
    body = (HOOKS / "pre-push").read_text()
    commands = platform_commands()
    assert (
        "uv run pytest --cov-fail-under=90" in commands
        and "uv run mypy src" in commands
    )
    for command in commands:
        assert command in body, command
    assert "RIFFLE_REQUIRE_POSTGRES=1 uv run pytest --cov-fail-under=90" in body
    assert "scripts/affected.py origin/main test-linux" in body
