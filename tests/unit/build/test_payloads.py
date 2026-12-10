"""Payloads SQL cannot read, turned into the JSON a staging model reads.

Also players as keyed pseudonyms.
"""

import dataclasses
import json
from datetime import UTC, datetime

import pytest

from riffle.build import payloads, players
from riffle.captures.index import Capture
from riffle.common.errors import Unreadable

AT = datetime(2026, 12, 2, tzinfo=UTC)


def capture(source: str, feed: str) -> Capture:
    fields = {field.name: "" for field in dataclasses.fields(Capture)}
    return Capture(
        **fields
        | {
            "source": source,
            "feed": feed,
            "stamp": AT,
            "at": AT,
            "status": 200,
            "offset": 0,
        }
    )


def test_a_payload_of_a_source_that_needs_no_turning_is_handed_back_unchanged():
    assert payloads.rows(capture("scryfall", "bulk/default_cards"), b"[1]") == b"[1]"


def test_a_zip_that_is_not_one_is_refused_by_its_digest():
    with pytest.raises(Unreadable, match="is not a zip"):
        payloads.rows(capture("goatbots", "price-history"), b"not a zip")


def test_a_page_that_is_not_an_events_page_gives_no_rows():
    assert (
        json.loads(payloads.rows(capture("mtgo", "index/2026-12"), b"<html></html>"))
        == []
    )


def test_an_exported_spreadsheets_columns_are_named_in_lower_case_with_underscores():
    body = "﻿Binder Name,Purchase price currency\nTrade,USD\n".encode()

    assert json.loads(payloads.rows(capture("manabox", "collection"), body)) == [
        {"binder_name": "Trade", "purchase_price_currency": "USD"}
    ]


def test_a_player_has_the_same_pseudonym_under_one_key_and_another_under_another():
    one = players.pseudonym("mtgo", "alice", b"one key")

    assert one == players.pseudonym("mtgo", "alice", b"one key")
    assert one != players.pseudonym("mtgo", "alice", b"another key")
    assert one != players.pseudonym("melee", "alice", b"one key")


def test_without_the_key_in_the_environment_there_is_no_key(monkeypatch):
    monkeypatch.delenv(players.KEY, raising=False)
    assert players.key() is None

    monkeypatch.setenv(players.KEY, "secret")
    assert players.key() == b"secret"
