"""The owner's collection, read from a build's private dataset.

    holdings(build)
        each lot he holds now, with how many copies it holds
    value(holdings, prices)
        what each lot is worth at the newest sell price of its printing
    newest(prices, currency)
        each printing and finish's newest sell price
    cheapest(priced, offers)
        each card's price: the lowest of its printings' newest prices
    ledger(build)
        each transaction of his books, with its lines
    gains(build)
        the gains and losses of the copies his books took, as the core works them out

A lot's count is never stored: it is the sum of the lot's lines on the inventory account
of the ledger, so the two cannot disagree. A price is never converted: lots are valued
in one currency, at prices given in it, and a lot with no price in that currency is said
to have none rather than guessed at. Money is an exact decimal, never a float, and the
books follow the core's ledger (``core/contracts/sync/README.md``), so gains are the
core's, never a copy of its rule.

This package imports only ``riffle.build``, ``riffle.common``, ``riffle_core``, and the
standard library.
"""

from riffle.collection.reading import (
    INVENTORY,
    Holding,
    Line,
    Transaction,
    Valued,
    Values,
    cheapest,
    gains,
    holdings,
    ledger,
    newest,
    value,
)

__all__ = [
    "INVENTORY",
    "Holding",
    "Line",
    "Transaction",
    "Valued",
    "Values",
    "cheapest",
    "gains",
    "holdings",
    "ledger",
    "newest",
    "value",
]
