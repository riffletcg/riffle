"""The words for a problem's code, filled from the core's own messages."""

import pytest

from riffle.common import messages
from riffle.common.errors import Unreadable

WORDS = {
    "copies": "{count, plural, =0 {No copies} one {One copy of {name}} other {# copies of {name}}}.",
    "zone": "{zone, select, sideboard {In the sideboard} other {In the deck}}: {name}.",
    "open": "{name",
}


@pytest.fixture
def words(monkeypatch):
    monkeypatch.setattr(messages, "_words", lambda _language: WORDS)


def test_the_shipped_messages_give_a_known_code_its_words():
    assert messages.text("list.name_unknown", {"name": "Mountain"}) == "Nothing is named “Mountain”."


def test_a_plural_picks_an_exact_case_then_one_then_other_and_counts_with_a_hash(words):
    said = [messages.text("copies", {"count": n, "name": "Sol Ring"}) for n in (0, 1, 3)]

    assert said == ["No copies.", "One copy of Sol Ring.", "3 copies of Sol Ring."]


def test_a_select_picks_its_case_or_other(words):
    assert messages.text("zone", {"zone": "sideboard", "name": "Duress"}) == "In the sideboard: Duress."
    assert messages.text("zone", {"zone": "main", "name": "Duress"}) == "In the deck: Duress."


def test_a_code_with_no_words_is_given_as_its_code_and_values(words):
    assert messages.text("list.nothing", {"b": 2, "a": 1}) == "list.nothing (a=1, b=2)"


def test_a_pattern_with_an_unclosed_brace_is_an_error(words):
    with pytest.raises(ValueError, match="an unclosed brace"):
        messages.text("open", {"name": "x"})


def test_a_language_with_no_messages_is_unreadable():
    with pytest.raises(Unreadable):
        messages.text("list.name_unknown", {}, language="zz")
