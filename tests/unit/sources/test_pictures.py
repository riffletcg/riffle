"""Asking for a source's pictures: its definition, and what one request comes to."""

from dataclasses import replace
from datetime import timedelta

import httpx
import pytest

from riffle.sources.definition import BadDefinition
from riffle.sources.http import Client
from riffle.sources.pace import Limits
from riffle.sources.pictures import Outcome, Pictures, Served, kind, served
from tests.providers.support import NOW, Site, defined

HOST = "pictures.example"
URL = f"https://{HOST}/art.png"
PNG = b"\x89PNG\r\n\x1a\n" + b"\0" * 32


def test_a_picture_is_known_by_its_first_bytes_whatever_it_is_called():
    assert kind(PNG) == "png"
    assert kind(b"RIFF\0\0\0\0WEBPVP8 ") == "webp"
    assert kind(b"GIF89a") == "gif"
    assert kind(b"<html>") == ""


def test_a_definition_says_how_its_pictures_are_served_or_that_it_serves_none():
    fab = defined("fabcube")
    table = {"hosts": [HOST], "requests": 2, "window_seconds": 10, "max_bytes": 1000}

    assert served(replace(fab, options={"pictures": table})) == Served(
        "fabcube", (HOST,), Limits(2, timedelta(seconds=10)), 1000, fab.held
    )
    assert served(replace(fab, options={})) is None
    del table["max_bytes"]
    with pytest.raises(BadDefinition, match="fabcube's pictures have no max_bytes"):
        served(replace(fab, options={"pictures": table}))


@pytest.mark.parametrize(
    ("page", "outcome", "detail"),
    [
        ((200, PNG), Outcome.PICTURE, ""),
        ((200, b"<html>moved</html>"), Outcome.FAILED, "the answer is not a picture"),
        (
            (200, PNG[:8], {"Content-Length": "40"}),
            Outcome.FAILED,
            "the answer is 8 bytes, short of the 40",
        ),
        ((404, b""), Outcome.MISSING, "answered 404"),
        ((429, b"slow", {"Retry-After": "60"}), Outcome.THROTTLED, "answered 429"),
        ((500, b"oops"), Outcome.FAILED, "answered HTTP/1.1 500 Internal Server Error"),
        (httpx.ConnectTimeout("timed out"), Outcome.FAILED, "timed out"),
    ],
)
def test_one_request_comes_to_a_picture_a_miss_a_pause_or_a_failure_that_says_why(
    page, outcome, detail
):
    site = Site({URL: page})
    limits = Limits(requests=1, window=timedelta(seconds=1))
    client = Client([HOST], transport=httpx.MockTransport(site), clock=lambda: NOW)

    answer = Pictures(
        Served("example", (HOST,), limits, 1000), client, lambda: NOW
    ).fetch(URL)

    assert answer.outcome is outcome
    assert answer.detail.startswith(detail)
    assert answer.body == (PNG if outcome is Outcome.PICTURE else b"")
    assert answer.not_before == (
        NOW + timedelta(seconds=60) if outcome is Outcome.THROTTLED else None
    )
