"""Wizards of the Coast's rules documents for Magic.

They are the comprehensive rules and the tournament documents.

The comprehensive rules are a plain-text file linked from Magic's rules page; the
tournament rules and the infraction procedure guide are PDFs linked from the page of
rules documents for stores and event organizers. Each new version is put at a new
address.

The source is held, and this collector never runs: Wizards' terms forbid scripts on its
websites. A person downloads each document by hand and hands it over with ``riffle
captures add --url``, which keeps it where this collector would have, with the address
it came from.
"""

from riffle.sources.rules import Rules


class Wizards(Rules):
    """Magic's rules documents, as Wizards of the Coast publishes them."""

    name = "wizards"
