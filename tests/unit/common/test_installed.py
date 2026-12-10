from importlib import metadata

from riffle.common import installed


def test_the_version_is_the_installed_distribution_s():
    assert installed.version() == metadata.version("riffle")


def test_a_checkout_that_was_never_installed_says_version_zero(monkeypatch):
    def missing(name):
        raise metadata.PackageNotFoundError(name)

    monkeypatch.setattr(metadata, "version", missing)
    assert installed.version() == installed.UNINSTALLED
