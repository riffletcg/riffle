"""What is collected and by what right: the source definitions, and the private rights register.

A source's definition is handed over as its table, for the package that knows what a
definition holds to read. The register is not in this repository: it is read from the data
directory's private curation folder when that is there, and a machine without it has none.
"""

from pathlib import Path
from typing import Any

from riffle.common.files import layout
from riffle.curation.reading import VERSION, Table, each, folder, rest

_SOURCE = Table(
    required={"name": str, "store": str, "hosts": [str], "pace": dict},
    optional={"version": VERSION},
    open=True,
)
_ROW = Table(required={"source": str}, optional={"version": VERSION}, open=True)


def sources(root: Path | None = None) -> dict[str, dict[str, Any]]:
    """Return every source's definition table by the source's name."""
    found = each(folder(root) / "sources", _SOURCE, name="name")
    return {name: rest(table) for name, table in found.items()}


def register(root: Path | None = None) -> dict[str, dict[str, Any]]:
    """Return the rights register's row for each source, by source; none where there is no register.

    Args:
        root: The private curation folder; the data directory's own when not given.
    """
    private = layout().private_curation if root is None else root
    found = each(private / "register", _ROW, name="source")
    return {source: rest(row) for source, row in found.items()}
