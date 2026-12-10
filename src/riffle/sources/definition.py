"""A source's definition: the data a person maintains about how to ask it.

The definition is read from a table, as the curation readers hand it over: the store its
captures go to, the hosts a request may go to, the feeds whose addresses are fixed, the
terms pages kept as a feed of their own, the limits its pace enforces, its attribution
text, and options only its provider reads. What can only be learned from the source (a
tcgcsv set's address, a Scryfall download link) is not here; the provider works it out.

A definition that says ``held`` names a source no collector may ask yet, with the
reason: its terms are unread, or the rights register does not yet allow what would be
kept.
"""

from collections.abc import Mapping
from dataclasses import dataclass, field
from datetime import timedelta
from typing import Any

from riffle.common.errors import RiffleError
from riffle.sources.contract import Feed
from riffle.sources.pace import Limits

STORES = ("captures", "captures-private")


class BadDefinition(RiffleError):
    """A source's definition lacks something or holds the wrong kind of value."""


@dataclass(frozen=True)
class Definition:
    """One source, as its definition file describes it."""

    name: str
    store: str
    hosts: tuple[str, ...]
    limits: Limits
    feeds: tuple[Feed, ...] = ()
    terms: tuple[Feed, ...] = ()
    attribution: str = ""
    options: Mapping[str, Any] = field(default_factory=dict)
    held: str = ""
    """Why no collector may ask the source yet; empty when one may."""

    def feed(self, name: str) -> Feed:
        """Return the fixed feed of that name."""
        for feed in self.feeds:
            if feed.name == name:
                return feed
        raise BadDefinition(f"{self.name}'s definition has no feed named {name!r}")

    def option(self, name: str) -> Any:
        """Return one of the provider's own options."""
        try:
            return self.options[name]
        except KeyError:
            raise BadDefinition(
                f"{self.name}'s definition has no option {name!r}"
            ) from None


def _seconds(table: Mapping[str, Any], key: str, default: timedelta) -> timedelta:
    return timedelta(seconds=table[key]) if key in table else default


def _feed(source: str, table: Mapping[str, Any]) -> Feed:
    try:
        return Feed(
            name=table["name"],
            url=table["url"],
            accept=table.get("accept", "*/*"),
            max_bytes=int(table["max_bytes"]),
            needs=table.get("needs"),
            kind=table.get("kind", ""),
            absent=tuple(table.get("absent", (404,))),
        )
    except KeyError as e:
        raise BadDefinition(f"a feed of {source} has no {e.args[0]}") from None


def read(table: Mapping[str, Any]) -> Definition:
    """Build a definition from its table.

    Raises:
        BadDefinition: The table lacks a required key or names an unknown store.
    """
    try:
        name = table["name"]
        pace = table["pace"]
        store = table["store"]
        if store not in STORES:
            raise BadDefinition(
                f"{name}'s store is {store!r}, not one of {', '.join(STORES)}"
            )
        budget = table.get("budget", {})
        default = Limits(
            requests=int(pace["requests"]),
            window=timedelta(seconds=pace["window_seconds"]),
        )
        limits = Limits(
            requests=default.requests,
            window=default.window,
            gap=_seconds(pace, "gap_seconds", default.gap),
            pauses=tuple(timedelta(seconds=s) for s in pace.get("pause_seconds", ()))
            or default.pauses,
            recent=_seconds(pace, "recent_seconds", default.recent),
            backoff=_seconds(pace, "backoff_seconds", default.backoff),
            backoff_cap=_seconds(pace, "backoff_cap_seconds", default.backoff_cap),
            daily=budget.get("requests_a_day"),
            order=tuple(budget.get("order", ())),
            levels=int(pace.get("levels", 0)),
        )
        return Definition(
            name=name,
            store=store,
            hosts=tuple(table["hosts"]),
            limits=limits,
            feeds=tuple(_feed(name, feed) for feed in table.get("feeds", ())),
            terms=tuple(
                _feed(name, {"max_bytes": 8 << 20, **feed})
                for feed in table.get("terms", ())
            ),
            attribution=table.get("attribution", ""),
            options=dict(table.get("options", {})),
            held=table.get("held", ""),
        )
    except KeyError as e:
        raise BadDefinition(f"a source's definition has no {e.args[0]}") from None
