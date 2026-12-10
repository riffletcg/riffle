"""riffle ingest prices and riffle prices log: the earlier system's daily prices.

The first keeps them and the second reads them.
"""

import typer

from riffle import config, vault
from riffle.cli import _common as common
from riffle.cli._contract import FAILED, FOUND, Json, _echo, document, fail
from riffle.ingest.remote import tcgcsv
from riffle.ops import ingest as workflow


def ingest_prices(
    delay: float = typer.Option(0.1, min=0, help="Seconds between tcgcsv requests."),
) -> None:
    """Keep today's prices from seven sources.

    The sources are tcgcsv, Cardmarket, Scryfall, MTGJSON, GoatBots, Card Kingdom, and
    Mana Pool.

    The platform's riffle captures collect replaces it as riffle cutover moves each
    source.
    """
    with common._run("riffle ingest prices") as tracker:
        snap = workflow.snapshot_prices(tracker, online=True, delay=delay)
        if snap is not None:
            _summary(snap)


def _summary(snapshot: tcgcsv.Snapshot) -> None:
    """Print a day's tcgcsv prices in one line."""
    _echo(f"tcgcsv prices: {snapshot.day} · {snapshot.requests} requests")


def prices_log(
    cards: list[str] = typer.Argument(
        None,
        help="The cards, by name.",
        show_default="every unticked #mtg/buy line's card",
    ),
    json_: Json = False,
) -> None:
    """Print each card's price on every Scryfall day kept, a line a card a day.

    Each line is date | card | paper | tix, by the rule deck prices use: what
    _log/prices.md held. Exits 3 when a card isn't known or no day is kept, and 1 when a
    day can't be read. The platform's riffle analysis run pricing replaces it once
    riffle cutover moves it.
    """
    from riffle.analysis import pricing
    from riffle.export import obsidian
    from riffle.ingest.remote import scryfall

    days = scryfall.price_days()
    if not days:
        fail("no Scryfall price days kept yet; riffle sync keeps one a day", FOUND)
    unknown = failed = False
    if cards:
        names = cards
    else:
        unreadable: vault.Unreadable = []
        names = vault.buy_cards(common._vault(config.load())[1], unreadable)
        for path, why in unreadable:
            _echo(
                f"  ! can't read {path} ({why}); its buy lines are left out", err=True
            )
    with common._catalog() as cat:
        # Each card's id, with its name as the catalog has it.
        wanted: dict[str, str] = {}
        for name in names:
            card_id = cat.resolve(name)
            if card_id is None:
                _echo(
                    f"no card named {name!r}"
                    if cards
                    else f"  ! buy list: unmatched {name}",
                    err=True,
                )
                unknown = unknown or bool(cards)
            else:
                wanted[card_id] = cat.name(card_id)
        printings = cat.price_printings(wanted)
    order = sorted(wanted, key=lambda card_id: wanted[card_id])
    logged = []
    for day, path in days:
        try:
            prices = pricing.on_day(
                printings, scryfall.day_prices(path, pricing.scryfall_ids(printings))
            )
        except scryfall.Unreadable as e:
            _echo(f"  ! {day}: {e}; that day is left out", err=True)
            failed = True
        else:
            logged += [
                (day.isoformat(), wanted[card_id], prices[card_id]) for card_id in order
            ]
    if json_:
        document(
            [
                {"day": day, "card": name, "usd": held.usd, "tix": held.tix}
                for day, name, held in logged
            ]
        )
    else:
        for each in logged:
            typer.echo(obsidian.price_line(*each))
    if failed or unknown:
        raise typer.Exit(FAILED if failed else FOUND)
