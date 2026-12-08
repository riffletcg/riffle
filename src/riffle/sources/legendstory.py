"""Legend Story Studios' Flesh and Blood rules, linked from its rules and policy page.

The comprehensive rules, the tournament rules and policy, and the procedure and penalty
guide are each a file linked from the page; each new version is put at a new address.

The source is held, and this collector never runs: the studio's site terms forbid
copying its contents into another work. A person downloads each document by hand, the
comprehensive rules as plain text from rules.fabtcg.com, and hands it over with ``riffle
captures add --url``.
"""

from riffle.sources.rules import Rules


class LegendStory(Rules):
    """Flesh and Blood's rules documents, as Legend Story Studios publishes them."""

    name = "legendstory"
