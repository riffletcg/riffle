"""Readers for the versioned files a person maintains about the data.

Everything a person decides about the data is a TOML file in the ``curation`` folder at
the top of the repository: the games, their formats and tags, the currencies, vendors,
and condition scales, Flesh and Blood's Living Legend points, the sources, the aliases,
corrections, and exclusions, the quality gates, and each dataset's description. Nothing
else reads those files; every package asks this one. Each reader takes the folder to
read, which is the checkout's own unless another is given, and refuses a file that is
damaged or not of its shape with an error naming the file.

This package imports only ``riffle.common`` and the standard library.
"""

from riffle.curation.collecting import register, sources
from riffle.curation.format import (
    LEGALITIES,
    STATUSES,
    Format,
    Limit,
    Pool,
    Requirement,
    Section,
    formats,
    legality,
)
from riffle.curation.game import Game, Legend, archetypes, games, living_legend, tags
from riffle.curation.market import (
    ConditionMapping,
    Conditions,
    Currency,
    Grade,
    Vendor,
    conditions,
    currencies,
    vendors,
)
from riffle.curation.publishing import (
    CONSENTED,
    Gate,
    Known,
    Quality,
    datasets,
    quality,
)
from riffle.curation.repairs import Exclusion, aliases, corrections, exclusions, merges

__all__ = [
    "CONSENTED",
    "LEGALITIES",
    "STATUSES",
    "ConditionMapping",
    "Conditions",
    "Currency",
    "Exclusion",
    "Format",
    "Game",
    "Gate",
    "Grade",
    "Known",
    "Legend",
    "Limit",
    "Pool",
    "Quality",
    "Requirement",
    "Section",
    "Vendor",
    "aliases",
    "archetypes",
    "conditions",
    "corrections",
    "currencies",
    "datasets",
    "exclusions",
    "formats",
    "games",
    "legality",
    "living_legend",
    "merges",
    "quality",
    "register",
    "sources",
    "tags",
    "vendors",
]
