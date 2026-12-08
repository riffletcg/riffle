"""Format legality.

Per-card status comes from Scryfall's `legalities`; deck rules (size, copy
limits, sideboard, commander color identity) live here.
"""

import re
from dataclasses import dataclass, field

from riffle.analysis.resolve import resolve_deck
from riffle.common.colours import in_order
from riffle.models import CardRules, Deck, DeckEntry
from riffle.store import Catalog


@dataclass(frozen=True)
class FormatRules:
    """What a format asks of a deck's size, copies, sideboard, and command zone."""

    size: int
    """The fewest cards in the main deck, or the exact count when ``exact``."""
    exact: bool = False
    copies: int = 4
    sideboard: int = 15
    """The most sideboard cards; 0 for a format with no sideboard."""
    commander: bool = False
    """Whether the format has a command zone.

    A format with one holds the deck to its commanders' colour identity."""


_CONSTRUCTED = FormatRules(60)
_COMMANDER = FormatRules(100, exact=True, copies=1, sideboard=0, commander=True)

# Keys match Scryfall's `legalities` keys.
FORMAT_RULES: dict[str, FormatRules] = {
    **dict.fromkeys(
        (
            "standard",
            "future",
            "pioneer",
            "explorer",
            "modern",
            "legacy",
            "vintage",
            "pauper",
            "premodern",
            "oldschool",
            "historic",
            "timeless",
            "alchemy",
            "penny",
        ),
        _CONSTRUCTED,
    ),
    "commander": _COMMANDER,
    "duel": _COMMANDER,
    "paupercommander": _COMMANDER,
    "predh": _COMMANDER,
    "brawl": _COMMANDER,
    "standardbrawl": FormatRules(60, exact=True, copies=1, sideboard=0, commander=True),
    "oathbreaker": FormatRules(60, exact=True, copies=1, sideboard=0, commander=True),
    "gladiator": FormatRules(100, exact=True, copies=1, sideboard=0),
}

ALIASES = {
    "edh": "commander",
    "cedh": "commander",
    "duelcommander": "duel",
    "pdh": "paupercommander",
    "pauperedh": "paupercommander",
    "historicbrawl": "brawl",
    "pennydreadful": "penny",
}

_WORDS = {
    "two": 2,
    "three": 3,
    "four": 4,
    "five": 5,
    "six": 6,
    "seven": 7,
    "eight": 8,
    "nine": 9,
    "ten": 10,
}
_ANY_NUMBER = re.compile(r"a deck can have any number of cards named", re.IGNORECASE)
_UP_TO = re.compile(r"a deck can have up to (\w+) cards named", re.IGNORECASE)
_PAIRING = ("partner", "friends forever", "choose a background", "doctor's companion")


def normalize_format(fmt: str) -> str:
    """Return a format's key as Scryfall's ``legalities`` writes it, from any name."""
    key = re.sub(r"[\s_-]+", "", fmt.strip().lower())
    return ALIASES.get(key, key)


def status(card_id: str, fmt: str, catalog: Catalog) -> str:
    """Return a card's status in a format.

    It is legal, not_legal, banned, restricted, or unknown.
    """
    r = catalog.rules([card_id]).get(card_id)
    return r.legalities.get(normalize_format(fmt), "unknown") if r else "unknown"


def copy_limit(
    card_id: str, fmt: str, catalog: Catalog, r: CardRules | None = None
) -> int | None:
    """Return how many copies of a card one deck may hold; None for any number.

    Args:
        card_id: The card.
        fmt: The format.
        catalog: Where the card's rules are read.
        r: The card's rules, when they are already at hand.
    """
    fmt = normalize_format(fmt)
    r = r or catalog.rules([card_id]).get(card_id)
    if r:
        if "Basic" in r.type_line and "Land" in r.type_line:
            return None
        if _ANY_NUMBER.search(r.oracle_text):
            return None
        m = _UP_TO.search(r.oracle_text)
        if m and m[1].lower() in _WORDS:
            return _WORDS[m[1].lower()]
        if r.legalities.get(fmt) == "restricted":
            return 1
    elif catalog.is_basic(card_id):
        return None
    rules = FORMAT_RULES.get(fmt)
    return rules.copies if rules else 4


@dataclass
class Issue:
    """One rule a deck breaks, or something about it to look at."""

    severity: str
    """``error`` or ``warning``."""
    message: str
    card: str | None = None


ERROR, WARNING = "error", "warning"


@dataclass
class LegalityReport:
    """Every issue a deck has in one format."""

    slug: str
    format: str
    issues: list[Issue] = field(default_factory=list)

    @property
    def errors(self) -> list[Issue]:
        """Return the rules the deck breaks."""
        return self._of(ERROR)

    @property
    def warnings(self) -> list[Issue]:
        """Return what to look at that breaks no rule."""
        return self._of(WARNING)

    @property
    def legal(self) -> bool:
        """Say whether the deck breaks no rule."""
        return not self.errors

    def error(self, message: str, card: str | None = None) -> None:
        """Record a rule the deck breaks."""
        self.issues.append(Issue(ERROR, message, card))

    def warn(self, message: str, card: str | None = None) -> None:
        """Record something to look at that breaks no rule."""
        self.issues.append(Issue(WARNING, message, card))

    def _of(self, severity: str) -> list[Issue]:
        return [issue for issue in self.issues if issue.severity == severity]


def can_be_commander(r: CardRules) -> bool:
    """Say whether a card can lead a deck: a legendary creature or one that says so."""
    front = r.type_line.split(" // ")[0]
    return (
        "Legendary" in front and "Creature" in front
    ) or "can be your commander" in r.oracle_text.lower()


def _pairs(r: CardRules) -> bool:
    """Say whether a card can share the command zone.

    Partners, backgrounds, and companion pairs can.
    """
    text = r.oracle_text.lower()
    return (
        any(k in text for k in _PAIRING)
        or "Background" in r.type_line
        or "Doctor" in r.type_line
    )


def _matched(entries: list[DeckEntry]) -> list[tuple[str, DeckEntry]]:
    """Return the entries resolved to a card, each paired with its card id."""
    return [(e.card_id, e) for e in entries if e.card_id]


def check_deck(deck: Deck, catalog: Catalog, fmt: str | None = None) -> LegalityReport:
    """Return every rule a deck breaks in a format.

    With no format given, use the one its note names.
    """
    fmt = normalize_format(fmt or deck.format)
    rep = LegalityReport(deck.slug, fmt)
    rules = FORMAT_RULES.get(fmt)
    if rules is None:
        rep.error(f"unknown format '{fmt}'")
        return rep

    for name in resolve_deck(deck, catalog):
        rep.error("not matched to a card", name)
    matched = _matched(deck.entries)
    found = catalog.rules({card_id for card_id, _ in matched})
    card_rules = {card_id: found.get(card_id) for card_id, _ in matched}
    _check_size(deck, rules, fmt, rep)
    _check_cards(matched, card_rules, rules, fmt, catalog, rep)
    if rules.commander:
        _check_commanders(deck, catalog, card_rules, fmt, rep)
    return rep


def _check_size(deck: Deck, rules: FormatRules, fmt: str, rep: LegalityReport) -> None:
    """Record whether each zone of the deck is the size its format asks.

    The zones are the main deck, the sideboard, and the command zone.
    """
    commanders = deck.board("commander")
    main = sum(e.quantity for e in deck.board("main"))
    if rules.exact:
        total = main + sum(e.quantity for e in commanders)
        if total != rules.size:
            rep.error(f"{total} cards — {fmt} decks are exactly {rules.size}")
        extra = sum(e.quantity for e in deck.board("sideboard"))
        if extra:
            rep.warn(f"{extra} sideboard cards ignored — {fmt} has no sideboard")
    else:
        side = sum(
            e.quantity for e in deck.entries if e.board in {"sideboard", "companion"}
        )
        if main < rules.size:
            rep.error(
                f"{main} cards in the main deck — {fmt} needs at least {rules.size}"
            )
        if side > rules.sideboard:
            rep.error(f"{side} sideboard cards — max {rules.sideboard}")
        if commanders:
            rep.warn(f"commander section ignored — {fmt} has no command zone")


def _check_cards(
    matched: list[tuple[str, DeckEntry]],
    card_rules: dict[str, CardRules | None],
    rules: FormatRules,
    fmt: str,
    catalog: Catalog,
    rep: LegalityReport,
) -> None:
    """Record each card's format status, and its copies over main deck and sideboard.

    A format with a command zone counts the commanders and leaves the sideboard out.
    """
    totals: dict[str, int] = {}
    for card_id, e in matched:
        if e.board != ("sideboard" if rules.commander else "commander"):
            totals[card_id] = totals.get(card_id, 0) + e.quantity
    for card_id, n in totals.items():
        name = catalog.name(card_id)
        r = card_rules[card_id]
        if r is None:
            rep.warn("no legality data", name)
        else:
            st = r.legalities.get(fmt)
            if st == "banned":
                rep.error(f"banned in {fmt}", name)
            elif st == "not_legal":
                rep.error(f"not legal in {fmt}", name)
            elif st is None:
                rep.warn(f"Scryfall has no {fmt} legality for this card", name)
            limit = copy_limit(card_id, fmt, catalog, r)
            if limit is not None and n > limit:
                why = "restricted" if st == "restricted" else f"max {limit}"
                rep.error(f"{n} copies — {why}", name)


def _check_commanders(
    deck: Deck,
    catalog: Catalog,
    card_rules: dict[str, CardRules | None],
    fmt: str,
    rep: LegalityReport,
) -> None:
    """Record whether the commanders can lead and can pair.

    Also record whether every card is within their colour identity.
    """
    cmdrs = [card_id for card_id, _ in _matched(deck.board("commander"))]
    if not deck.board("commander"):
        rep.error("no commander — add a Commander section")
        return
    if len(cmdrs) > 2 and fmt != "oathbreaker":
        rep.error(f"{len(cmdrs)} commanders — at most 2")
    cmdr_rules = [card_rules[card_id] for card_id in cmdrs]
    if fmt != "oathbreaker":
        for card_id, r in zip(cmdrs, cmdr_rules, strict=True):
            if r and not can_be_commander(r):
                rep.warn(
                    "not a legendary creature — check it can lead",
                    catalog.name(card_id),
                )
        pairable = [r is not None and _pairs(r) for r in cmdr_rules]
        if len(cmdrs) == 2 and not all(pairable):
            rep.warn(
                "two commanders, but not both partner / background / companion pairs"
            )

    identity = {c for r in cmdr_rules if r for c in r.color_identity}
    seen: set[str] = set()
    for card_id, e in _matched(deck.entries):
        if e.board not in {"commander", "sideboard"} and card_id not in seen:
            seen.add(card_id)
            r = card_rules[card_id]
            outside = in_order(
                [c for c in (r.color_identity if r else ()) if c not in identity]
            )
            if outside:
                rep.error(
                    f"outside color identity ({''.join(outside)})",
                    catalog.name(card_id),
                )
