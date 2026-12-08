"""Riffle: card game tooling — collection, decks, prices, metagame.

Invariants:
  * card_id, Riffle's own ID for a card, is the key. Names are resolved to it once, at
    the edge.
  * Colors are ordered WUBRG, never alphabetically.
  * The vault is a render target; only _generated/ and _log/ are written.
"""

from riffle.common.colours import WUBRG
from riffle.common.installed import version

__version__ = version()

__all__ = ["WUBRG", "__version__"]
