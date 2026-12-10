"""Fixtures of the release tests."""

import pytest

from tests.unit.releases.support import Here, here


@pytest.fixture
def at(tmp_path, monkeypatch) -> Here:
    """A data directory holding the two days' builds.

    It has local buckets, a stand-in signer, and Zenodo.
    """
    return here(tmp_path, monkeypatch)
