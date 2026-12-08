"""Times as Riffle keeps and shows them.

Everything Riffle writes to disk is UTC: its files, its logs, and the dates in its
notes. What it prints to a terminal is local time, with the zone. A source's data is
dated by the source's own clock, never this machine's, and a price day is never
converted.
"""

import sys
from datetime import UTC, date, datetime

from riffle.common.times import now as now

MINUTE = "%Y-%m-%d %H:%M"


def today() -> date:
    """Return today in UTC by this module's ``now``: the date Riffle's records go under.

    It reads ``now`` here rather than being ``riffle.common.times.today``, so code that
    sets this module's clock sets the day with it.
    """
    return now().date()


def local(t: datetime, fmt: str = MINUTE) -> str:
    """Write t in this machine's time, with the zone's name: 2026-09-28 05:00 MDT."""
    t = t.astimezone()
    return f"{t.strftime(fmt)} {t.tzname()}"


def utc(t: datetime, fmt: str = MINUTE) -> str:
    """Write t in UTC, saying so: 2026-09-28 11:00 UTC."""
    return f"{t.astimezone(UTC).strftime(fmt)} UTC"


def shown(t: datetime, fmt: str = MINUTE) -> str:
    """Write t as printed: local time on a terminal, else UTC, job logs included."""
    return local(t, fmt) if sys.stdout.isatty() else utc(t, fmt)
