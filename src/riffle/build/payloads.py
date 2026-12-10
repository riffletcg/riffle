"""Turn a payload SQL cannot read into the JSON a staging model reads.

Most sources serve JSON, which the parser reads as it is. A few serve something else: a
zip of JSON files, a web page with its data in a script, a spreadsheet a person
exported, a list written as text, or a publisher's rules document as text or a PDF. Each
is turned here into JSON whose rows the feed's staging model declares, keeping every
value as the source wrote it, so that what a value means is still decided in SQL. A
payload whose source needs no turning is handed back unchanged.
"""

import csv
import io
import json
import re
from collections.abc import Callable

from riffle.captures import Capture, reading
from riffle.common.errors import Unreadable
from riffle.sources import bodies, goatbots, mtgo, rulebook

EVENT = re.compile(r"events/(?P<slug>.+)")
HEADER = re.compile(r"[^0-9a-z]+")


def _zip(capture: Capture, body: bytes) -> list[tuple[str, bytes]]:
    """Return every file of a zip with its name, in the order of their names.

    Raises:
        Unreadable: The payload is not an intact zip.
    """
    archive = bodies.open_zip(body)
    if archive is None:
        raise Unreadable(capture.sha256, "is not a zip")
    with archive:
        found = []
        for name in sorted(archive.namelist()):
            held = bodies.zip_entry(archive, name, reading.MOST)
            if isinstance(held, str):
                raise Unreadable(capture.sha256, held)
            found.append((name, held))
    return found


def _goatbots(capture: Capture, body: bytes) -> bytes:
    """Return a GoatBots zip as JSON: the card definitions or each day's prices, by id.

    A price file is one record of prices by card id, named for its day; the files are
    joined into a list of days without reading them, so a year's archive stays one pass.
    """
    files = _zip(capture, body)
    named = dict(files)
    if capture.feed == goatbots.CARDS:
        return (
            b'{"cards": ' + (named.get(goatbots.CARD_FILE, b"").strip() or b"{}") + b"}"
        )
    days = goatbots.price_days(list(named))
    parts = [
        b'{"day": "'
        + day.isoformat().encode()
        + b'", "prices": '
        + (named[name].strip() or b"{}")
        + b"}"
        for day, name in sorted(days.items())
    ]
    return b'{"days": [' + b", ".join(parts) + b"]}"


def _mtgo(capture: Capture, body: bytes) -> bytes:
    """Return an event page's deck lists as one row, beside the event's slug."""
    found = EVENT.fullmatch(capture.feed)
    data = (
        mtgo.lists(body.decode("utf-8", errors="replace"))
        if found is not None
        else None
    )
    return json.dumps(
        [] if found is None or data is None else [data | {"slug": found["slug"]}]
    ).encode()


def _spreadsheet(capture: Capture, body: bytes) -> bytes:
    """Return an exported spreadsheet as a row a line.

    Each column is named in lower case with underscores.
    """
    text = body.decode("utf-8-sig", errors="replace")
    rows = [
        {
            HEADER.sub("_", name.strip().lower()).strip("_"): value
            for name, value in row.items()
            if name
        }
        for row in csv.DictReader(io.StringIO(text))
    ]
    return json.dumps(rows, ensure_ascii=False).encode()


def _rulebook(capture: Capture, body: bytes) -> bytes:
    """Return a rules capture and its address as the one row its staging model reads."""
    read = rulebook.document(
        body, f"{capture.source} {capture.feed} (sha256 {capture.sha256})"
    )
    return json.dumps([{"url": capture.url, **read}], ensure_ascii=False).encode()


def _text(capture: Capture, body: bytes) -> bytes:
    """Return a list written as text as one row: its name and its text."""
    return json.dumps(
        [{"name": capture.feed, "text": body.decode("utf-8-sig", errors="replace")}]
    ).encode()


TURNED: dict[str, Callable[[Capture, bytes], bytes]] = {
    "goatbots": _goatbots,
    "mtgo": _mtgo,
    "manabox": _spreadsheet,
    "lists": _text,
    "wizards": _rulebook,
    "legendstory": _rulebook,
}
"""The sources whose payloads are turned into JSON, by source."""


def rows(capture: Capture, body: bytes) -> bytes:
    """Return a capture's payload as JSON a staging model reads.

    Raises:
        Unreadable: The payload is not what its source serves.
    """
    turn = TURNED.get(capture.source)
    return body if turn is None else turn(capture, body)
