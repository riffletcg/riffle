"""Star Wars: Legion's catalog: its units, upgrades, and kits, and the points of each document.

The publisher prints the data on its cards and in dated points documents and serves no file
of it, so the source is the file a chosen keeper of that data serves, in the shape the
staging models read. Until one is chosen and its terms are read, the definition is held.
"""

from riffle.sources.documents import Documents


class Legion(Documents):
    """Star Wars: Legion's catalog."""

    name = "legion"
