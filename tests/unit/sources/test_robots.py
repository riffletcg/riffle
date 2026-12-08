from datetime import UTC, datetime, timedelta

import pytest

from riffle.sources import robots
from riffle.sources.contract import Request
from riffle.sources.http import Exchange

NOW = datetime(2026, 12, 2, 12, tzinfo=UTC)
FILE = """
# Rules for everyone, then for us.
User-agent: *
Disallow: /private/
Allow: /private/open
Disallow: /*.zip$

User-agent: riffle
User-agent: other
Disallow: /decklist/secret
"""


def answer(status, body=b""):
    request = Request("GET", "https://example.test/robots.txt", ())
    return Exchange(request, f"HTTP/1.1 {status} X", (), body)


def may(path, text=FILE, agent="riffle/1.0"):
    return robots.allowed(f"https://example.test{path}", robots.parse(text, NOW), agent)


def test_the_file_that_governs_an_address_is_at_the_root_of_its_host():
    assert (
        robots.address("https://www.example.test/a/b?c=1")
        == "https://www.example.test/robots.txt"
    )


def test_a_group_that_names_the_agent_is_used_in_place_of_the_group_for_everyone():
    assert not may("/decklist/secret")
    assert may("/private/x"), (
        "the rules for everyone do not bind an agent with its own group"
    )
    assert not may("/private/x", agent="someone")


def test_the_longest_matching_rule_wins_and_allow_wins_a_tie():
    assert may("/private/open", agent="someone")
    assert not may("/private/closed", agent="someone")
    assert may("/x", "User-agent: *\nDisallow: /x\nAllow: /x")


def test_a_star_matches_any_run_and_a_dollar_ends_the_path():
    assert not may("/files/prices.zip", agent="someone")
    assert may("/files/prices.zip.txt", agent="someone")


def test_an_empty_disallow_allows_everything_and_no_matching_rule_allows():
    assert may("/anything", "User-agent: *\nDisallow:")
    assert may("/anything", "")


def test_robots_txt_itself_may_always_be_asked_for():
    assert may("/robots.txt", "User-agent: *\nDisallow: /")


@pytest.mark.parametrize("status", [401, 403, 404, 410])
def test_a_host_that_refuses_its_robots_file_has_no_rules(status):
    rules = robots.read(answer(status), NOW)

    assert robots.allowed("https://example.test/x", rules)


@pytest.mark.parametrize(
    "exchange", [answer(503), Exchange(Request("GET", "u", ()), error="timed out")]
)
def test_a_host_whose_robots_file_cannot_be_reached_is_closed(exchange):
    rules = robots.read(exchange, NOW)

    assert rules.closed
    assert not robots.allowed("https://example.test/x", rules)


def test_a_robots_file_is_read_again_after_a_day():
    rules = robots.read(answer(200, FILE.encode()), NOW)

    assert not rules.stale(NOW + timedelta(hours=23))
    assert rules.stale(NOW + robots.MAX_AGE)
    assert not robots.allowed("https://example.test/decklist/secret", rules)
