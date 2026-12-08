"""The version of Riffle running, named by every record of a run and every request."""

from importlib import metadata

UNINSTALLED = "0"


def version() -> str:
    """Return Riffle's installed version; ``0`` for a checkout never installed."""
    try:
        return metadata.version("riffle")
    except metadata.PackageNotFoundError:
        return UNINSTALLED
