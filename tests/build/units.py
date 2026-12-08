"""Price and check an army list from the shared unit tables alone.

This is what the components proof asks.

The tables are the catalog's own: items, units, profiles, item_profiles, options, costs,
and rules_editions, read into DuckDB. Nothing a game keeps in a table of its own is
read. The list is read and matched to items by the core, and the format's sizes, counts,
copies, and named rules are checked by the core; what the core does not do, this does
from the tables:

- A unit's size is the models its list line names, counted by the unit's own profiles (a
  line "9x Intercessor" is nine models with the profile Intercessor); a line that names
  none is the unit at its smallest priced size.
- A unit costs its own cost row for that size in the edition. Every other choice on its
  line is an option: it must be one the options table gives the unit in the edition, the
  choices of each option group must keep within the group's bounds, and each costs its
  cost row taken through the unit, or its own where there is none.
- The army's points are the sum of its lines, each times its count, held to the format's
  points limit. The core's own points limit, which sums one number an item, is left to
  this.
"""

import json
from dataclasses import dataclass, field
from typing import Any

import duckdb
import pyarrow as pa
import riffle_core

from riffle import curation

TABLES = (
    "items",
    "units",
    "profiles",
    "item_profiles",
    "options",
    "costs",
    "rules_editions",
)
"""The shared tables the proof reads, and no others."""

MODELS = """
select profiles.name, profiles.profile_id
from item_profiles join profiles using (profile_id, edition_id)
where item_profiles.item_id = $unit and item_profiles.edition_id = $edition
    and profile_type = 'Unit'
"""
OPTIONS = """
select option_id, items.name, option_group, min, max
from options join items on items.item_id = option_id
where options.item_id = $unit and edition_id = $edition
"""
SMALLEST = """
select min(models_min) from costs
where item_id = $unit and context_id = $unit and edition_id = $edition
"""
FIELDS = """
select item_id, items.name, component, faction, role, keywords
from items left join units using (item_id)
where item_id in (select unnest($ids))
"""
COST = """
select amount
from costs
where item_id = $item and context_id in ($context, $item) and edition_id = $edition
    and cost_type = 'points' and models_min <= $models
    and $models <= coalesce(models_max, $models)
order by context_id = $context desc, models_min desc, recorded_at desc
limit 1
"""


@dataclass
class Priced:
    """An army list priced and checked: line points, the total, and every problem."""

    lines: list[int] = field(default_factory=list)
    total: int = 0
    problems: list[tuple[str, dict[str, Any]]] = field(default_factory=list)

    @property
    def legal(self) -> bool:
        return not self.problems


def tables(rows: dict[str, pa.Table]) -> duckdb.DuckDBPyConnection:
    """Hold the shared tables in a database, each by its name."""
    database = duckdb.connect()
    for name in TABLES:
        database.register(name, rows[name])
    return database


def _one(database: duckdb.DuckDBPyConnection, query: str, **values: Any) -> Any:
    found = database.execute(query, values).fetchone()
    return None if found is None else found[0]


def _line(database, entry, edition: str, priced: Priced) -> int:
    """Price one resolved line and say what is wrong with it."""
    unit, name = entry.item_id, entry.entry.name
    models_of = dict(
        database.execute(MODELS, {"unit": unit, "edition": edition}).fetchall()
    )
    allowed = {
        riffle_core.fold_name(option_name).text: (option_id, group, low, high)
        for option_id, option_name, group, low, high in database.execute(
            OPTIONS, {"unit": unit, "edition": edition}
        ).fetchall()
    }
    models, taken = 0, []
    for choice in entry.entry.options:
        if choice.name in models_of:
            models += choice.count
        elif riffle_core.fold_name(choice.name).text in allowed:
            taken.append(
                (allowed[riffle_core.fold_name(choice.name).text], choice.count)
            )
        else:
            priced.problems.append(
                ("option_not_allowed", {"unit": name, "option": choice.name})
            )
    groups: dict[str, list[Any]] = {}
    for (_option, group, low, high), count in taken:
        groups.setdefault(group, [low, high, 0])[2] += count
    for group, (_low, high, count) in groups.items():
        if high is not None and count > high:
            priced.problems.append(
                (
                    "too_many_options",
                    {"unit": name, "group": group, "count": count, "max": high},
                )
            )
    if not models:
        models = _one(database, SMALLEST, unit=unit, edition=edition)
    own = _one(
        database, COST, item=unit, context=unit, edition=edition, models=models or 0
    )
    if own is None:
        priced.problems.append(("points_unknown", {"unit": name, "models": models}))
        own = 0
    extra = 0
    for (option, _group, _low, _high), count in taken:
        cost = _one(
            database,
            COST,
            item=option,
            context=unit,
            edition=edition,
            models=models or 0,
        )
        if cost is None:
            priced.problems.append(("points_unknown", {"unit": name, "option": option}))
        extra += (cost or 0) * count
    return own + extra


def _rows(database: duckdb.DuckDBPyConnection, ids: list[str]) -> list[riffle_core.Row]:
    """Give the core each item's fields from the shared tables, to check a list over."""
    found = database.execute(FIELDS, {"ids": ids}).fetchall()
    return [
        riffle_core.Row(
            item,
            {
                key: value
                for key, value in {
                    "name": name,
                    "component": component,
                    "faction": faction,
                    "rank": role,
                    "type": " ".join(keywords or ()),
                }.items()
                if value
            },
        )
        for item, name, component, faction, role, keywords in found
    ]


def price(
    database: duckdb.DuckDBPyConnection,
    game: str,
    format_: str,
    text: str,
    edition: str,
) -> Priced:
    """Read, match, price, and check an army list against a format.

    It works under one edition of the rules.
    """
    listed = riffle_core.parse_list(game, text)
    names = [
        riffle_core.NameRow(item, name, None)
        for item, name in database.execute(
            "select item_id, name from items where game_id = $game and component = "
            "'unit'",
            {"game": game},
        ).fetchall()
    ]
    resolved = riffle_core.resolve_list(listed, names, [], None)
    priced = Priced(problems=[(each.code, each.params) for each in resolved.problems])
    for entry in resolved.entries:
        if entry.item_id is not None:
            line = _line(database, entry, edition, priced)
            priced.lines.append(line)
            priced.total += line * entry.entry.count
    document = curation.formats(game)[format_].document()
    most = [
        each["max"] for each in document.get("limits", ()) if each["limit"] == "points"
    ]
    document["limits"] = [
        each for each in document.get("limits", ()) if each["limit"] != "points"
    ]
    ids = sorted({entry.item_id for entry in resolved.entries if entry.item_id})
    checked = riffle_core.check_list(
        resolved, json.dumps(document), _rows(database, ids), "paper", None
    )
    priced.problems += [(each.code, each.params) for each in checked.problems]
    if most and priced.total > min(most):
        priced.problems.append(
            ("too_many_points", {"total": priced.total, "max": min(most)})
        )
    return priced
