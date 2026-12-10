"""Fixtures of the build tests: the small project in place of the package's own."""

from functools import cache
from pathlib import Path
from tempfile import TemporaryDirectory

import pytest

from riffle.build import driver, project
from riffle.build.project import Project
from tests.build.support import PROJECT


@cache
def _declared() -> Project:
    with TemporaryDirectory(prefix="riffle-small-") as scratch:
        return project.read(Path(scratch))


@pytest.fixture
def small(monkeypatch):
    """Run the driver over a project of two datasets, so a build takes a second."""
    monkeypatch.setattr(project, "TRANSFORM", PROJECT)
    monkeypatch.setattr(driver, "declared", _declared)
