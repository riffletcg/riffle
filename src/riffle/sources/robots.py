"""robots.txt, read per host and obeyed.

A host's file is fetched like any feed, kept for at most a day, and asked before any
request to that host. The rules are the Robots Exclusion Protocol's: the group for the
most specific matching user agent applies, else the group for ``*``; within it the
longest matching rule wins and an allow wins a tie; ``*`` matches any run of characters
and ``$`` the end of the path. A host that answers a client error for its robots.txt has
no rules. One that cannot be reached or answers a server error is treated as disallowing
everything until it can be read.
"""

import re
from dataclasses import dataclass
from datetime import datetime, timedelta
from urllib.parse import quote, urlsplit

from riffle.sources.http import Exchange, Undecodable, decoded

AGENT = "riffle"
MAX_AGE = timedelta(days=1)
MAX_BYTES = 512 << 10


@dataclass(frozen=True)
class Rule:
    """One line of a group: whether it allows or disallows, and the path it names."""

    allow: bool
    path: str


@dataclass(frozen=True)
class Rules:
    """One host's rules as read at one time."""

    fetched: datetime
    groups: tuple[tuple[tuple[str, ...], tuple[Rule, ...]], ...] = ()
    closed: str = ""
    """Why everything is disallowed, when the file could not be read."""

    def stale(self, now: datetime) -> bool:
        """Say whether the file must be read again before the next request."""
        return now - self.fetched >= MAX_AGE


def address(url: str) -> str:
    """Return the address of the robots.txt that governs a URL."""
    parts = urlsplit(url)
    return f"{parts.scheme}://{parts.netloc}/robots.txt"


def parse(text: str, fetched: datetime) -> Rules:
    """Read a robots.txt file's text into its groups of rules."""
    groups: list[tuple[list[str], list[Rule]]] = []
    agents: list[str] | None = None
    for raw in text.splitlines():
        key, colon, value = raw.split("#", 1)[0].partition(":")
        key, value = key.strip().lower(), value.strip()
        if colon and key == "user-agent":
            if agents is None:
                agents = []
                groups.append((agents, []))
            agents.append(value.lower())
        elif colon and key in ("allow", "disallow") and groups:
            agents = None
            if value:
                groups[-1][1].append(Rule(key == "allow", value))
    return Rules(
        fetched, tuple((tuple(names), tuple(rules)) for names, rules in groups)
    )


def read(exchange: Exchange, fetched: datetime) -> Rules:
    """Turn the exchange of a robots.txt request into rules."""
    status = exchange.status
    if status is None or status >= 500:
        return Rules(
            fetched, closed=exchange.error or f"its robots.txt answered HTTP {status}"
        )
    if not 200 <= status < 300:
        return Rules(fetched)
    try:
        body = decoded(exchange, MAX_BYTES, partial=True)
    except Undecodable as e:
        return Rules(fetched, closed=f"its robots.txt cannot be read: {e}")
    return parse(body.decode("utf-8", errors="replace"), fetched)


def _matches(pattern: str, path: str) -> bool:
    anchored = pattern.endswith("$")
    parts = (pattern[:-1] if anchored else pattern).split("*")
    expression = ".*".join(re.escape(part) for part in parts) + (
        "$" if anchored else ""
    )
    return re.match(expression, path) is not None


def _group(rules: Rules, agent: str) -> tuple[Rule, ...]:
    named = [
        group
        for names, group in rules.groups
        if any(n != "*" and n in agent for n in names)
    ]
    if named:
        return tuple(rule for group in named for rule in group)
    return tuple(
        rule for names, group in rules.groups if "*" in names for rule in group
    )


def allowed(url: str, rules: Rules, agent: str = AGENT) -> bool:
    """Say whether the rules let this agent ask for a URL."""
    if rules.closed:
        return False
    parts = urlsplit(url)
    path = quote(parts.path or "/", safe="/%*$") + (
        f"?{parts.query}" if parts.query else ""
    )
    if path == "/robots.txt":
        return True
    best: Rule | None = None
    for rule in _group(rules, agent.lower()):
        if _matches(rule.path, path):
            longer = best is None or len(rule.path) > len(best.path)
            tie = best is not None and len(rule.path) == len(best.path) and rule.allow
            if longer or tie:
                best = rule
    return best is None or best.allow
