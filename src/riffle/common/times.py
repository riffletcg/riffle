"""The one clock, and the forms a time takes on disk.

Everything Riffle keeps is UTC. A timestamp is ISO 8601 ending in ``Z``; a time read
without a zone is refused, never guessed. A source's own stamp is kept as the source gave
it and converted only where it is compared.
"""

from datetime import UTC, date, datetime
from email.utils import parsedate_to_datetime


def now() -> datetime:
    """Return the current time in UTC."""
    return datetime.now(UTC)


def today() -> date:
    """Return the current UTC date."""
    return now().date()


def stamp(at: datetime) -> str:
    """Write a time as ISO 8601 in UTC, to the second, or finer when it has a fraction."""
    if at.tzinfo is None:
        raise ValueError(f"a time without a zone cannot be written: {at!r}")
    at = at.astimezone(UTC)
    spec = "microseconds" if at.microsecond else "seconds"
    return at.isoformat(timespec=spec).replace("+00:00", "Z")


def compact(at: datetime) -> str:
    """Write a time in UTC to the second with no separators, as a file or a build is named."""
    return f"{at.astimezone(UTC):%Y%m%dT%H%M%SZ}"


def parse(text: str) -> datetime:
    """Read an ISO 8601 time that names its zone, and return it in UTC."""
    at = datetime.fromisoformat(text)
    if at.tzinfo is None:
        raise ValueError(f"a time without a zone cannot be read: {text!r}")
    return at.astimezone(UTC)


def stamp_optional(at: datetime | None) -> str | None:
    """Write a time as ``stamp`` does; None when there is no time."""
    return None if at is None else stamp(at)


def parse_optional(text: str | None) -> datetime | None:
    """Read a time as ``parse`` does; None when there is no text."""
    return None if text is None else parse(text)


def http_date(text: str | None) -> datetime | None:
    """Read an HTTP date, such as a Last-Modified, in UTC; None when it is not one.

    A date that names no zone is not an HTTP date and is refused.
    """
    try:
        at = parsedate_to_datetime(text or "")
    except (TypeError, ValueError, IndexError):
        return None
    return None if at.tzinfo is None else at.astimezone(UTC)
