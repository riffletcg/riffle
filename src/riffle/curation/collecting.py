"""What is collected and by what right.

It reads the source definitions and the private rights register.

A source's definition is handed over as its table, for the package that knows what a
definition holds to read. The register is not in this repository: it is read from the
data directory's private curation folder when that is there, and a machine without it
has none.
"""

from pathlib import Path
from typing import Any

from riffle.common.errors import Unreadable
from riffle.common.files import layout
from riffle.curation.reading import VERSION, Table, each, folder, rest

_SOURCE = Table(
    required={"name": str, "store": str, "hosts": [str], "pace": dict},
    optional={
        "version": VERSION,
        "internal_only": bool,
        "show_handle": bool,
        "win_rates": bool,
        "profile_url": str,
        "title": str,
        "games": [str],
    },
    open=True,
)
_ROW = Table(required={"source": str}, optional={"version": VERSION}, open=True)


def sources(root: Path | None = None) -> dict[str, dict[str, Any]]:
    """Return every source's definition table by the source's name.

    Raises:
        Unreadable: A file is not of its shape, or names a profile page that is not an
            https address with ``{handle}`` in it, or names one without the title and
            games a person picking the source to claim a handle reads.
    """
    found = each(folder(root) / "sources", _SOURCE, name="name")
    for name, table in found.items():
        page = table.get("profile_url", "")
        path = folder(root) / "sources" / f"{name}.toml"
        if page and not (page.startswith("https://") and "{handle}" in page):
            raise Unreadable(
                path,
                "profile_url should be an https address with {handle} in it, and is "
                f"{page!r}",
            )
        if page and not (table.get("title") and table.get("games")):
            raise Unreadable(
                path, "a source with a profile_url needs a title and games"
            )
    return {name: rest(table) for name, table in found.items()}


def register(root: Path | None = None) -> dict[str, dict[str, Any]]:
    """Return the rights register's row by source; none where there is no register.

    Args:
        root: The private curation folder; the data directory's own when not given.
    """
    private = layout().private_curation if root is None else root
    found = each(private / "register", _ROW, name="source")
    return {source: rest(row) for source, row in found.items()}
