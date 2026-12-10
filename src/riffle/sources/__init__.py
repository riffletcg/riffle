"""The sources Riffle collects from, each behind one of two shapes.

A provider is built from the source's definition, a client, the source's state, and a
read-only view of what the store holds. It asks and reads; it never writes. ``provider``
builds the one for a definition, and ``PROVIDERS`` lists every source by name.
"""

from collections.abc import Callable
from datetime import datetime

from riffle.common import times
from riffle.sources.cardkingdom import CardKingdom
from riffle.sources.cardmarket import Cardmarket
from riffle.sources.consented import Consented
from riffle.sources.contract import (
    FAILURES,
    KEEPS,
    Check,
    Discovered,
    Feed,
    Fetched,
    Item,
    Known,
    Outcome,
    Provider,
    QueueProvider,
    Request,
    Stamp,
)
from riffle.sources.definition import BadDefinition, Definition
from riffle.sources.fabcube import Fabcube
from riffle.sources.goatbots import Goatbots
from riffle.sources.http import Client
from riffle.sources.legendstory import LegendStory
from riffle.sources.legion import Legion
from riffle.sources.manapool import ManaPool
from riffle.sources.mtgjson import Mtgjson
from riffle.sources.mtgo import Mtgo
from riffle.sources.scryfall import Scryfall
from riffle.sources.state import State
from riffle.sources.tcgcsv import Tcgcsv
from riffle.sources.wizards import Wizards

Build = Callable[
    [Definition, Client, State, Known | None, Callable[[], datetime]],
    Provider | QueueProvider,
]

PROVIDERS: dict[str, Build] = {
    "cardkingdom": CardKingdom,
    "cardmarket": Cardmarket,
    "consented": Consented,
    "fabcube": Fabcube,
    "goatbots": Goatbots,
    "legendstory": LegendStory,
    "legion": Legion,
    "manapool": ManaPool,
    "mtgjson": Mtgjson,
    "mtgo": Mtgo,
    "scryfall": Scryfall,
    "tcgcsv": Tcgcsv,
    "wizards": Wizards,
}


def provider(
    definition: Definition,
    client: Client,
    state: State,
    known: Known | None = None,
    clock: Callable[[], datetime] = times.now,
) -> Provider | QueueProvider:
    """Build the provider for a source's definition.

    Raises:
        BadDefinition: No provider is written for a source of that name.
    """
    try:
        build = PROVIDERS[definition.name]
    except KeyError:
        raise BadDefinition(
            f"no provider is written for a source named {definition.name!r}"
        ) from None
    return build(definition, client, state, known, clock)


__all__ = [
    "FAILURES",
    "KEEPS",
    "PROVIDERS",
    "BadDefinition",
    "Check",
    "Client",
    "Definition",
    "Discovered",
    "Feed",
    "Fetched",
    "Item",
    "Known",
    "Outcome",
    "Provider",
    "QueueProvider",
    "Request",
    "Stamp",
    "State",
    "provider",
]
