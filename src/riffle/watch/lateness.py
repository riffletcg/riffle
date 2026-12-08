"""When a list is late, from its own publish times; riffle.sources.lateness says why.

judge is riffle.sources.lateness.is_late, under the name the watch's callers use.
"""

from riffle.sources.lateness import (
    ALLOWED,
    HISTORY,
    LEAST_GAPS,
    MARGIN,
    WINDOW,
    Verdict,
    margin,
    ratios,
    usual,
)
from riffle.sources.lateness import is_late as judge

__all__ = [
    "ALLOWED",
    "HISTORY",
    "LEAST_GAPS",
    "MARGIN",
    "WINDOW",
    "Verdict",
    "judge",
    "margin",
    "ratios",
    "usual",
]
