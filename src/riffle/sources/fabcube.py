"""The Flesh and Blood card data set a volunteer keeps in a repository: its cards and its sets.

Each card carries its printings, one for each set, edition, art variation, and foiling, so
the cards file alone says every printing there is; the sets file says each set's name and
when each of its editions came out.
"""

from riffle.sources.documents import Documents


class Fabcube(Documents):
    """The Flesh and Blood card data set."""

    name = "fabcube"
