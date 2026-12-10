"""What every source of whole JSON documents is tested for.

It adds to the outcomes all sources share.
"""

from riffle.sources import Outcome
from tests.providers.support import fetch


def is_a_list(name: str, feed_name: str, whole: bytes) -> None:
    """A whole document of rows is a list, stamped by its headers and the fetch."""
    fetched = fetch(name, feed_name, whole)

    assert fetched.outcome is Outcome.LIST, fetched.detail
    assert fetched.body == whole
    assert fetched.stamp.basis == "fetched"


def empty(name: str, feed_name: str) -> None:
    """A document that holds no rows is empty."""
    fetched = fetch(name, feed_name, b"[]")

    assert fetched.outcome is Outcome.EMPTY
    assert fetched.detail == "it holds no rows"


def partial(name: str, feed_name: str, whole: bytes) -> None:
    """A document cut short, not a list, or not JSON is partial, and says which."""
    for body, why in (
        (whole[:-5], "it does not close as JSON: it is cut off"),
        (b'{"error": "rate limited"}', "it is not a list of rows"),
        (b"<html>Not Found</html>", "it does not open as JSON"),
        (b'[{"name": "Island"},]', "it is not JSON"),
    ):
        fetched = fetch(name, feed_name, body)

        assert fetched.outcome is Outcome.PARTIAL, body
        assert fetched.detail == why
