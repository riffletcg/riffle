"""The owner's lists, their cards, and their formats, written as Markdown notes in a folder he names.

    export(build_id, path)    a page per list, per linked card, and per format the lists name
    link(name)                the one way a page links a card or another page

A note a person wrote is read and never written. Riffle writes only its own folders,
``_generated`` and ``_log``; there a note is written whole, and only when what it says has
changed, so the same data a day later writes nothing. A note Riffle no longer makes is
pruned, but never a README; one that went missing is written again. A sync service's
conflict copy is named and never read, and a note that is not UTF-8 is skipped and named.

A card's page links no picture: the pictures are kept by ``riffle.pictures``, which this
package may not import.

This package imports only ``riffle.common``, ``riffle.curation``, ``riffle.build``,
``riffle.lists``, ``riffle.collection``, and the standard library.
"""

from riffle.notes.exporting import export
from riffle.notes.links import link, safe_name
from riffle.notes.writing import Exported, NotWritten

__all__ = ["Exported", "NotWritten", "export", "link", "safe_name"]
