"""The order Magic writes its five colours in.

Riffle keeps it everywhere instead of the alphabet's.
"""

from collections.abc import Collection

WUBRG = ("W", "U", "B", "R", "G")
"""White, blue, black, red, and green."""


def in_order(colours: Collection[str]) -> list[str]:
    """Return colours in WUBRG order; other symbols, such as ``C``, follow as given."""
    return [colour for colour in WUBRG if colour in colours] + [
        each for each in colours if each not in WUBRG
    ]
