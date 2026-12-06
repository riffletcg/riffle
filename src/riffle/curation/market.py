"""The currencies prices are in, the vendors whose prices Riffle keeps, and the conditions they grade by."""

from dataclasses import dataclass
from pathlib import Path

from riffle.curation.reading import VERSION, Keyed, Table, folder, read

_CURRENCY = Table(
    required={"name": str, "kind": ("money", "in_game", "crafting")},
    optional={"game": str},
)
_CURRENCIES = Table(required={"version": VERSION, "currencies": Keyed(_CURRENCY)})
_VENDOR = Table(
    required={"name": str, "market": str, "currency": str, "sources": [str]},
    optional={"attribution": str, "affiliate": bool},
)
_VENDORS = Table(required={"version": VERSION, "vendors": Keyed(_VENDOR)})
_GRADE = Table(required={"grade": str, "label": str}, optional={"description": str})
_MAPPING = Table(
    required={
        "from_scale": str,
        "from_grade": str,
        "to_scale": str,
        "to_grade": str,
        "kind": ("exact", "nearest"),
    }
)
_CONDITIONS = Table(
    required={"version": VERSION, "scales": Keyed([_GRADE])}, optional={"mappings": [_MAPPING]}
)


@dataclass(frozen=True)
class Currency:
    """A unit of value: money, a game's own currency, or what a digital card is crafted with."""

    code: str
    name: str
    kind: str
    game: str | None = None


@dataclass(frozen=True)
class Vendor:
    """A seller or price publisher, in one market and one currency, and the sources that carry it."""

    code: str
    name: str
    market: str
    currency: str
    sources: tuple[str, ...]
    attribution: str = ""
    affiliate: bool = False


@dataclass(frozen=True)
class Grade:
    """One grade of a condition scale, best first within its scale."""

    scale: str
    grade: str
    rank: int
    label: str
    description: str | None = None


@dataclass(frozen=True)
class ConditionMapping:
    """How a grade of one scale reads on another: the same grade, or the nearest one."""

    from_scale: str
    from_grade: str
    to_scale: str
    to_grade: str
    kind: str


@dataclass(frozen=True)
class Conditions:
    """The condition scales vendors and graders use, and how a grade on one reads on another."""

    grades: tuple[Grade, ...]
    mappings: tuple[ConditionMapping, ...]


def currencies(root: Path | None = None) -> dict[str, Currency]:
    """Return every currency by its code."""
    table = read(folder(root) / "currencies.toml", _CURRENCIES)
    return {code: Currency(code=code, **row) for code, row in table["currencies"].items()}


def vendors(root: Path | None = None) -> dict[str, Vendor]:
    """Return every vendor by its code."""
    table = read(folder(root) / "vendors.toml", _VENDORS)
    return {
        code: Vendor(code=code, **{**row, "sources": tuple(row["sources"])})
        for code, row in table["vendors"].items()
    }


def conditions(root: Path | None = None) -> Conditions:
    """Return every condition scale's grades, best first, and the mappings between scales."""
    table = read(folder(root) / "conditions.toml", _CONDITIONS)
    return Conditions(
        grades=tuple(
            Grade(scale=scale, rank=rank, **grade)
            for scale, grades in table["scales"].items()
            for rank, grade in enumerate(grades, start=1)
        ),
        mappings=tuple(ConditionMapping(**mapping) for mapping in table.get("mappings", ())),
    )
