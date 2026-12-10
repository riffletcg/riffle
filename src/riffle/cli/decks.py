"""The earlier system's deck commands.

They cover legality, the deck notes, ownership, prices, likeness, and export.

Each reads the vault's deck notes and the Postgres catalog. The platform's riffle lists
and riffle analysis replace them, one at a time, as riffle cutover moves each reader.
"""

import unicodedata
from collections import Counter
from collections.abc import Collection, Sequence
from pathlib import Path
from typing import TYPE_CHECKING, Annotated

import typer

from riffle import config, vault
from riffle import sync as syncmod
from riffle.cli import _common as common
from riffle.cli._contract import FOUND, USAGE, Json, document, fail, one_of, write
from riffle.export import formats
from riffle.models import Deck

if TYPE_CHECKING:
    from riffle.analysis.legality import LegalityReport
    from riffle.analysis.similarity import Comparison
    from riffle.models.card import Face


def legal(
    deck: common.DecksRef,
    fmt: Annotated[
        str | None,
        typer.Option(
            "--format",
            "-f",
            help="Check against another format; the note's own when not given.",
            autocompletion=common._complete_legal_format,
        ),
    ] = None,
    json_: Json = False,
) -> None:
    """Check a deck is legal: size, copies, bans, sideboard, and color identity.

    all checks every deck. Exits 3 when a deck isn't legal. The platform's riffle
    analysis run legality replaces it once riffle cutover moves it.
    """
    from riffle.analysis import legality

    targets = common._decks_or_one(config.load(), deck)
    with common._catalog() as cat:
        reports = [legality.check_deck(d, cat, fmt) for d in targets]
    if json_:
        document(
            [
                {
                    "deck": r.slug,
                    "format": r.format,
                    "legal": r.legal,
                    "issues": r.issues,
                }
                for r in reports
            ]
        )
    else:
        for rep in reports:
            _verdict(rep)
    if not all(rep.legal for rep in reports):
        raise typer.Exit(FOUND)


def _verdict(rep: "LegalityReport") -> None:
    """Print a deck's legality: a line for the deck, then each error and warning."""
    head = f"{rep.slug} · {rep.format}"
    if rep.legal and not rep.warnings:
        typer.echo(f"✓ {head}")
    else:
        verdict = (
            "✓"
            if rep.legal
            else f"✗ {len(rep.errors)} error{'s' * (len(rep.errors) != 1)}"
        )
        typer.secho(f"{verdict} {head}", bold=True)
        for i in rep.errors + rep.warnings:
            mark = "✗" if i.severity == "error" else "!"
            typer.echo(f"  {mark} {i.card + ' — ' if i.card else ''}{i.message}")


def _text(value: object) -> str:
    """Return a frontmatter value as text: a list's items joined; nothing if missing."""
    if isinstance(value, list):
        return ", ".join(map(str, value))
    return "" if value is None else str(value)


def _columns(rows: Sequence[Sequence[str]], right: Collection[int] = ()) -> list[str]:
    """Return rows as lines of columns two spaces apart, each sized to its widest cell.

    Widths count terminal cells, so accented and wide characters line up; columns in
    `right` align right.
    """
    from rich.cells import cell_len

    widths = [max(map(cell_len, column)) for column in zip(*rows, strict=True)]
    lines = []
    for row in rows:
        cells = []
        for i, (cell, width) in enumerate(zip(row, widths, strict=True)):
            pad = " " * (width - cell_len(cell))
            cells.append(pad + cell if i in right else cell + pad)
        lines.append("  ".join(cells).rstrip())
    return lines


def _colors(deck: Deck) -> str:
    """Return the note's colors as letters, "WU"; "C" for colorless.

    Return nothing when the note doesn't say.
    """
    value = deck.meta.get("colors")
    if value is None:
        return ""
    letters = "".join(value if isinstance(value, list) else [str(value)]).upper()
    return letters or "C"


def _listed(value: object) -> list[object]:
    """Return a frontmatter value as a list: its items, a lone value, or nothing."""
    return [v for v in (value if isinstance(value, list) else [value]) if v is not None]


def _matches(value: object, wanted: str) -> bool:
    """Return whether a frontmatter value is wanted, in any case.

    A list is when any of its items is.
    """
    return any(str(v).lower() == wanted.lower() for v in _listed(value))


def _known(field: str, wanted: str | None, found: list[Deck]) -> None:
    """Refuse a value no deck note has, a typo or a missing note.

    The error names the values there are.
    """
    if (
        wanted is None
        or not found
        or any(_matches(d.meta.get(field), wanted) for d in found)
    ):
        return
    values = sorted({str(v) for d in found for v in _listed(d.meta.get(field))})
    if len(values) <= 12:
        hint = f"; the vault has {', '.join(values)}" if values else ""
    else:
        import difflib

        close = difflib.get_close_matches(wanted, values, n=3)
        hint = f"; close: {', '.join(close)}" if close else ""
    raise typer.BadParameter(
        f"no deck has {field} {wanted}{hint}", param_hint=f"'--{field}'"
    )


SORTS = ("name", "format", "strategy", "colors", "cards", "checked", "to-buy")


def decks(
    fmt: str = typer.Option(
        None, "--format", "-f", help="Only this format: commander, modern, …"
    ),
    strategy: str = typer.Option(
        None, "--strategy", help="Only this strategy: aggro, control, …"
    ),
    colors: str = typer.Option(
        None, "--colors", help="Exactly these colors, any order: wu; c for colorless"
    ),
    archetype: str = typer.Option(
        None, "--archetype", help="Only this archetype: tribal, ramp, …"
    ),
    to_buy: int = typer.Option(
        None, "--to-buy", min=0, help="At most N cards left to buy"
    ),
    sort: str = typer.Option(
        "name", "--sort", help="The column to sort by.", **one_of(SORTS)
    ),
    json_: Json = False,
) -> None:
    """List the deck notes: format, strategy, colors, cards, and each list's last check.

    Filters narrow it; --to-buy reads the collection and adds a column of cards still to
    buy. Exits 3 when no deck matches. The platform's riffle lists show replaces it once
    riffle cutover moves it.
    """
    wanted_colors = None
    if colors is not None:
        if not colors or set(colors.upper()) - set("WUBRGC"):
            raise typer.BadParameter(
                "letters from wubrg, or c for colorless", param_hint="'--colors'"
            )
        wanted_colors = set(colors.upper()) - {"C"}
    found = common._decks(common._mtg_dir(config.load()))
    for field, wanted in (
        ("format", fmt),
        ("strategy", strategy),
        ("archetype", archetype),
    ):
        _known(field, wanted, found)
    kept = [
        d
        for d in found
        if all(
            wanted is None or _matches(d.meta.get(field), wanted)
            for field, wanted in (
                ("format", fmt),
                ("strategy", strategy),
                ("archetype", archetype),
            )
        )
        and (wanted_colors is None or set(_colors(d)) - {"C"} == wanted_colors)
    ]
    short: dict[str, int] = {}
    if to_buy is not None or sort == "to-buy":
        from riffle.analysis.ownership import BUY, summary

        with common._setup() as (_, cat, inv):
            short = {
                d.slug: summary(syncmod.analyse(d, inv, cat).rows)[BUY] for d in kept
            }
        if to_buy is not None:
            kept = [d for d in kept if short[d.slug] <= to_buy]
    if not kept:
        if found:
            fail("no decks match", FOUND)
        return
    keys = {
        "name": lambda d: (d.slug,),
        "format": lambda d: (_text(d.meta.get("format")), d.slug),
        "strategy": lambda d: (_text(d.meta.get("strategy")), d.slug),
        "colors": lambda d: (_colors(d), d.slug),
        "cards": lambda d: (d.count(), d.slug),
        "checked": lambda d: (_text(d.meta.get("checked")), d.slug),
        "to-buy": lambda d: (short[d.slug], d.slug),
    }
    ordered = sorted(kept, key=keys[sort])
    if json_:
        document(
            [
                {
                    "deck": d.slug,
                    **{
                        field: d.meta.get(field)
                        for field in ("format", "strategy", "archetype", "checked")
                    },
                    "colors": _colors(d),
                    "cards": d.count(),
                    **({"to_buy": short[d.slug]} if short else {}),
                }
                for d in ordered
            ]
        )
        return
    rows = []
    for d in ordered:
        checked = _text(d.meta.get("checked"))
        row = [
            d.slug,
            _text(d.meta.get("format")),
            _text(d.meta.get("strategy")),
            _colors(d),
            f"{d.count()} cards",
            f"checked {checked}" if checked else "not checked",
        ]
        if short:
            row.append(f"{short[d.slug]} to buy")
        rows.append(row)
    for line in _columns(rows, right={4} | ({6} if short else set())):
        typer.echo(line)


SHOW = ("buy", "own", "all")


def own(
    deck: common.DeckRef,
    show: str = typer.Option(
        "buy",
        "--show",
        "-s",
        help="What to list: still to buy, owned, or both.",
        **one_of(SHOW),
    ),
    all_cards: bool = typer.Option(
        False, "--all", "-a", help="List both: the same as --show all."
    ),
    on_arena: bool = typer.Option(
        False, "--arena", help="Check against your Arena collection in place of paper."
    ),
    json_: Json = False,
) -> None:
    """List what to buy for a deck; each number is the copies in the deck.

    -a adds what you own. The platform's riffle analysis run ownership replaces it once
    riffle cutover moves it.
    """
    from riffle.analysis.ownership import BUY, MARK, OWN, summary, wildcards

    show = "all" if all_cards else show
    cfg = config.load()
    target = common._deck(cfg, deck)
    if on_arena and not cfg.arena_list.exists():
        fail("no Arena collection yet — run: riffle ingest arena <file>", USAGE)
    with common._catalog() as cat:
        inv = (
            syncmod.arena_inventory(cfg.arena_list, cat)
            if on_arena
            else common._inventory(cfg, cat)
        )
        rep = syncmod.analyse(target, inv, cat)
        wc = wildcards(rep.rows, cat) if on_arena else {}
    buy_word = "Craft" if on_arena else "Buy"
    wanted = {"buy": [BUY], "own": [OWN], "all": [BUY, OWN]}[show]
    s = summary(rep.rows)
    if json_:
        listed = [r for r in rep.rows if r.status in wanted]
        document(
            {
                "deck": target.slug,
                "cards": [
                    {
                        "name": r.name,
                        "card_id": r.card_id,
                        "needed": r.needed,
                        "owned": r.owned,
                        "status": r.status,
                    }
                    for r in listed
                ],
                "own": s[OWN],
                "buy": s[BUY],
                **({"wildcards": wc} if on_arena else {}),
                "unmatched": rep.unresolved,
            }
        )
        return
    for status in wanted:
        rows = [r for r in rep.rows if r.status == status]
        if rows and len(wanted) > 1:
            typer.secho(
                f"\n{buy_word if status == BUY else 'Own'} ({len(rows)})", bold=True
            )
        for r in rows:
            n = r.shortfall if status == BUY else r.needed
            extra = (
                f"  (own {r.owned} of {r.needed})"
                if status == BUY and r.partial
                else ""
            )
            typer.echo(f"{MARK[status]} {n:>2}  {r.name}{extra}")

    typer.echo(f"\n{MARK[OWN]} {s[OWN]} own · {MARK[BUY]} {s[BUY]} {buy_word.lower()}")
    if on_arena:
        typer.echo("wildcards: " + " · ".join(f"{n} {k}" for k, n in wc.items() if n))
    elif show == "buy" and s[OWN]:
        typer.echo("(-a to list what you own too)")
    if rep.unresolved:
        typer.echo(f"unmatched: {', '.join(rep.unresolved)}", err=True)


def price(
    deck: common.DeckRef,
    budget_tix: float = typer.Option(
        None, help="Compare the MTGO total to a budget in tix."
    ),
    json_: Json = False,
) -> None:
    """Price a deck: the paper cost to finish it, and the MTGO cost of the whole list.

    The platform's riffle analysis run pricing replaces it once riffle cutover moves it.
    """
    target = common._deck(config.load(), deck)
    with common._setup() as (_, cat, inv):
        rep = syncmod.analyse(target, inv, cat)
    dp = rep.price
    if json_:
        document(
            {
                "deck": target.slug,
                "usd_total": dp.usd_total,
                "usd_to_buy": dp.usd_to_buy,
                "tix_total": dp.tix_total,
                "budget_tix": budget_tix,
                "missing_on_mtgo": dp.missing_on_mtgo,
            }
        )
        return
    typer.echo(f"paper, whole deck    ${dp.usd_total:,.2f}")
    typer.echo(f"paper, still to buy  ${dp.usd_to_buy:,.2f}")
    typer.echo(f"MTGO, whole deck     {dp.tix_total:,.2f} tix")
    if budget_tix is not None:
        verdict = "fits" if dp.tix_total <= budget_tix else "over by"
        extra = (
            "" if dp.tix_total <= budget_tix else f" {dp.tix_total - budget_tix:,.2f}"
        )
        typer.echo(f"  {verdict}{extra} a {budget_tix:,.0f}-tix budget")
    if dp.missing_on_mtgo:
        typer.echo(f"not on MTGO: {', '.join(dp.missing_on_mtgo)}")


def _share(value: float | None) -> str:
    return "—" if value is None else f"{value:.2f}"


def _reading_order(name: str) -> str:
    """Return a name as a reader sorts it, accents and case aside.

    Andúril sorts with the A's, not after Z.
    """
    return "".join(
        c for c in unicodedata.normalize("NFKD", name) if not unicodedata.combining(c)
    ).casefold()


def _diff(cards: Counter[str]) -> str:
    """Write cards in reading order, the count before one held more than once.

    With no cards, write none.

    Semicolons go between them, since a legend's name may hold a comma.
    """
    if not cards:
        return "none"
    return "; ".join(
        f"{n} {name}" if n > 1 else name
        for name, n in sorted(cards.items(), key=lambda kv: _reading_order(kv[0]))
    )


def _zones(*decks: Deck) -> list[str]:
    """Return the zones to measure: main deck, and sideboard if any deck has one."""
    return (
        ["main", "sideboard"] if any(d.board("sideboard") for d in decks) else ["main"]
    )


def _measured(found: "Comparison") -> dict[str, object]:
    """Return what a comparison measured, for a JSON document."""
    return {
        "shared": found.shared,
        "only_a": found.only_a,
        "only_b": found.only_b,
        "swaps": found.swaps,
        "jaccard": found.jaccard,
        "a_in_b": found.a_in_b,
        "b_in_a": found.b_in_a,
        "only_a_cards": found.only_a_cards,
        "only_b_cards": found.only_b_cards,
    }


def compare(first: common.DeckRef, second: common.DeckRef, json_: Json = False) -> None:
    """Compare two decks zone by zone, basic lands aside.

    Says the cards they share, the swaps between them, Jaccard, how much of each is in
    the other, and whether one is a variant. The platform's riffle analysis run distance
    replaces it once riffle cutover moves it.
    """
    from riffle.analysis import similarity

    cfg = config.load()
    a, b = common._deck(cfg, first), common._deck(cfg, second)
    zones = _zones(a, b)
    with common._catalog() as cat:
        found = {
            z: similarity.compare(
                similarity.counts(a, cat, z), similarity.counts(b, cat, z)
            )
            for z in zones
        }
        said = similarity.verdict(a, b, found["main"].swaps, cat)
    if json_:
        document(
            {
                "a": a.slug,
                "b": b.slug,
                "verdict": said,
                "zones": {z: _measured(found[z]) for z in zones},
            }
        )
        return
    rows = [
        ["", *zones],
        ["shared", *(str(found[z].shared) for z in zones)],
        ["only in A", *(str(found[z].only_a) for z in zones)],
        ["only in B", *(str(found[z].only_b) for z in zones)],
        ["swaps", *(str(found[z].swaps) for z in zones)],
        ["Jaccard", *(_share(found[z].jaccard) for z in zones)],
        ["A in B", *(_share(found[z].a_in_b) for z in zones)],
        ["B in A", *(_share(found[z].b_in_a) for z in zones)],
    ]
    # the decks are A and B after the first line, so a long name doesn't widen the table
    typer.echo(f"{a.slug} (A) against {b.slug} (B), basic lands aside")
    for line in _columns(rows, right=set(range(1, len(zones) + 1))):
        typer.echo(f"  {line}")
    typer.echo(f"verdict: {said}")
    for z in zones:
        typer.echo(f"only in A, {z}: {_diff(found[z].only_a_cards)}")
        typer.echo(f"only in B, {z}: {_diff(found[z].only_b_cards)}")


def similar(
    deck: common.DeckRef,
    limit: int = typer.Option(
        10, "--limit", "-n", min=1, help="How many decks to list."
    ),
    json_: Json = False,
) -> None:
    """List the decks nearest one, by their main decks' swaps, basic lands aside.

    The candidates are the other deck notes in its format, and for Commander in its
    colors. The platform's riffle analysis run similarity replaces it once riffle
    cutover moves it.
    """
    from riffle.analysis import similarity

    cfg = config.load()
    # The vault's other decks are what it's compared with, whatever the deck.
    mtg = common._mtg_dir(cfg)
    target = common._deck(cfg, deck)
    # None for a list with neither a format nor a commander: every deck note is a
    # candidate
    fmt = similarity.deck_format(target)
    colors = (
        _colors(target)
        if fmt in similarity.MEASURED and target.meta.get("colors") is not None
        else None
    )
    # the target's own note is left out by its path: a list given by path is no note,
    # whatever its name
    here = Path(target.meta["path"]).resolve() if "path" in target.meta else None
    others = [
        d
        for d in common._decks(mtg)
        if (fmt is None or similarity.deck_format(d) == fmt)
        and Path(d.meta["path"]).resolve() != here
        and (colors is None or set(_colors(d)) == set(colors))
    ]
    if not others and not json_:
        if fmt is None:
            typer.echo("no deck note to compare it with")
        else:
            typer.echo(
                f"no other {fmt} deck "
                + ("in these colors" if colors is not None else "in this format")
            )
        return
    side = len(_zones(target, *others)) > 1 if others else False
    with common._catalog() as cat:
        mine = {z: similarity.counts(target, cat, z) for z in ("main", "sideboard")}
        found = []
        for d in others:
            main = similarity.compare(mine["main"], similarity.counts(d, cat))
            rest = (
                similarity.compare(
                    mine["sideboard"], similarity.counts(d, cat, "sideboard")
                )
                if side
                else None
            )
            found.append(
                (main, rest, d, similarity.is_variant(target, d, main.swaps, cat))
            )
    found.sort(
        key=lambda item: (item[0].swaps, -(item[0].jaccard or 0.0), item[2].slug)
    )
    shown = found[:limit]
    if json_:
        document(
            {
                "deck": target.slug,
                "format": fmt,
                "colors": colors,
                "candidates": len(others),
                "nearest": [
                    {
                        "deck": d.slug,
                        "variant": call,
                        "main": _measured(main),
                        **({"sideboard": _measured(rest)} if rest else {}),
                    }
                    for main, rest, d, call in shown
                ],
            }
        )
        return
    where = f"{fmt}, {colors}" if colors is not None else fmt or "any format"
    noun = "deck" if len(others) == 1 else "decks"
    typer.echo(
        f"nearest to {target.slug}: {where}; {len(shown)} of {len(others)} {noun}, "
        "basic lands aside"
    )
    rows = [["swaps", "Jaccard", *(["side"] if side else []), "verdict", "deck"]]
    for main, rest, d, call in shown:
        word = "—" if call is None else "variant" if call else "another deck"
        rows.append(
            [
                str(main.swaps),
                _share(main.jaccard),
                *([str(rest.swaps)] if rest else []),
                word,
                d.slug,
            ]
        )
    for line in _columns(rows, right={0, 1, 2} if side else {0, 1}):
        typer.echo(f"  {line}")


PINS = ("owned", "none")


def export_deck(
    deck: common.DecksRef,
    to: str = typer.Option(
        "moxfield", help="The form another app imports.", **one_of(formats.FORMATS)
    ),
    pin: str = typer.Option(
        "owned", help="Pin the printings you own, or none.", **one_of(PINS)
    ),
    out: Annotated[
        Path | None,
        typer.Option(
            "--out", "-o", help="Write to this file; a folder when the deck is all."
        ),
    ] = None,
) -> None:
    """Write a deck, or every deck with all, in the form another app imports.

    The platform's riffle lists write replaces it once riffle cutover moves it.
    """
    if deck == common.ALL and out is None:
        raise typer.BadParameter("exporting all decks needs --out <folder>")
    targets = common._decks_or_one(config.load(), deck)
    with common._setup() as (_, cat, inv):
        pins = formats.owned_printings(inv.holdings) if pin == "owned" else {}
        rendered = []
        for d in targets:
            rep = syncmod.analyse(d, inv, cat)
            rendered.append(
                (d, rep.unresolved, formats.render(to, rep.deck, rep.rows, cat, pins))
            )
    folder = out.expanduser() if deck == common.ALL and out else None
    if folder:
        try:
            folder.mkdir(parents=True, exist_ok=True)
        except OSError as e:
            fail(f"can't make {folder}: {e.strerror or e}")
    for d, unresolved, text in rendered:
        path = folder / f"{d.slug}-{to}.txt" if folder else out
        if path:
            write(path, text)
            typer.echo(f"wrote {path}")
        else:
            typer.echo(text, nl=False)
        if unresolved:
            typer.echo(
                f"{d.slug}: unmatched (left as written): {', '.join(unresolved)}",
                err=True,
            )


def card_cmd(
    name: str = typer.Argument(
        ..., help="The card's name: in full, its front face, or as a link writes it."
    ),
    open_page: bool = typer.Option(
        False, "--open", help="Open the card's page on Scryfall."
    ),
    json_: Json = False,
) -> None:
    """Show a catalog card: each face's text, the price, its legality, and your copies.

    The legality is in the formats your deck notes are in; the same facts a card's note
    holds. Reads only. The platform's riffle notes write replaces it once riffle cutover
    moves it.
    """
    import webbrowser

    from riffle.export import cards

    mtg = common._mtg_dir(config.load())
    with common._setup() as (_, cat, inv):
        card_id = cat.resolve(name)
        if card_id is None:
            fail(f"no card named {name!r}", FOUND)
        view = cat.card_views([card_id]).get(card_id)
        day = cat.prices_day()
        facts = [
            cards.price_line(
                cat.prices([card_id]).get(card_id), day.isoformat() if day else None
            ),
            cards.legality(cat.rules([card_id]).get(card_id), vault.formats(mtg)),
            cards.owned([h for h in inv.holdings if h.card_id == card_id]),
        ]
        full = cat.name(card_id)
    faces = view.faces if view else ()
    url = cards.scryfall_url(full, view)
    if json_:
        document(
            {
                "name": full,
                "card_id": card_id,
                "faces": [cards.face_lines(face) for face in faces],
                "facts": [fact for fact in facts if fact],
                "url": url,
            }
        )
    else:
        _shown(full, faces, [*facts, url])
    if open_page:
        webbrowser.open(url)


def _shown(name: str, faces: Sequence["Face"], facts: list[str]) -> None:
    """Print a card: its name unless it has one face, each face, then each fact."""
    from riffle.export import cards

    if len(faces) != 1:
        typer.echo(name)
    for face in faces:
        head, *rest = cards.face_lines(face)
        typer.echo(head)
        for line in rest:
            typer.echo(f"  {line}")
    for fact in facts:
        if fact:
            typer.echo(fact)
