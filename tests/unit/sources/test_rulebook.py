"""A rules document read into its sections, its glossary, and when it takes effect."""

import dataclasses
import json

import pytest

from riffle.build import payloads
from riffle.common.errors import Unreadable
from riffle.sources import rulebook
from tests.build import rules
from tests.unit.build.test_payloads import capture


def sections(read: dict) -> dict[str, tuple]:
    return {
        each["section"]: (each["heading"], each["text"]) for each in read["sections"]
    }


def test_a_text_document_is_read_past_its_contents_each_numbered_line_a_section():
    read = rulebook.text(rules.comprehensive(rules.FIRST))

    assert (read["form"], read["effective"], read["version"]) == (
        "text",
        "November 14, 2026",
        None,
    )
    assert [each["section"] for each in read["sections"]] == [
        "1", "100", "100.1", "100.1a", "101", "101.1", "101.2", "2", "200", "200.1",
        "7", "702", "702.1", "702.1a",
    ]  # fmt: skip
    assert [each["position"] for each in read["sections"]] == list(range(1, 15))
    assert sections(read)["101"] == ("Teapots", None)
    assert sections(read)["100.1a"] == (
        None,
        "A two-player game is a made-up game that begins with only two players.",
    )
    assert sections(read)["101.1"][1].endswith(
        "\nExample: A made-up player puts a teapot on the table. It has no colour."
    )


def test_a_glossary_is_a_term_a_paragraph_up_to_the_credits_each_with_what_it_means():
    read = rulebook.text(rules.comprehensive(rules.FIRST))

    assert read["terms"] == [
        {"term": "Biscuit", "text": "A made-up object a player draws. See rule 101.2."},
        {"term": "Teapots", "text": "A made-up kind of permanent."},
        {"term": "Kettle", "text": "A made-up thing no rule names."},
        {"term": "Steeping", "text": "A made-up keyword ability. See rule 702.1."},
    ]


def test_a_line_led_by_a_count_continues_a_section_a_repeated_number_keeps_its_first():
    body = b"1. Teapots\n\n1.1. A teapot pours.\n2 or more teapots pour together.\n"
    body += b"1.1. A teapot spills.\nIt is mopped up.\n"

    read = rulebook.text(body)

    assert sections(read) == {
        "1": ("Teapots", None),
        "1.1": (None, "A teapot pours.\n2 or more teapots pour together."),
    }


def test_a_pdf_is_read_for_its_outline_headings_in_order_and_what_its_first_page_says():
    read = rulebook.headings(rules.legend())

    assert (read["form"], read["effective"], read["version"], read["terms"]) == (
        "pdf",
        "October 10, 2026",
        "2.4.0",
        [],
    )
    assert sections(read) == {
        "1": ("Kettles", None),
        "1.0": ("General", None),
        "1.0.1": ("Boiling", None),
        "2": ("Saucers", None),
    }


def test_a_heading_without_a_number_is_a_section_named_by_its_heading():
    read = rulebook.headings(rules.tournament())

    assert list(sections(read).items())[:2] == [
        ("Introduction", ("", None)),
        ("1", ("Arriving", None)),
    ]


def test_a_captured_document_is_one_row_with_its_address_whichever_its_form():
    captured = dataclasses.replace(
        capture("wizards", "documents/tournament-rules"), url="https://media.example/a"
    )

    for body, form in (
        (rules.comprehensive(rules.FIRST), "text"),
        (rules.tournament(), "pdf"),
    ):
        (read,) = json.loads(payloads.rows(captured, body))

        assert (read["url"], read["form"]) == ("https://media.example/a", form)


def test_a_pdf_that_does_not_open_is_refused_by_its_digest():
    with pytest.raises(Unreadable, match="does not open as a PDF"):
        payloads.rows(
            capture("legendstory", "documents/comprehensive-rules"),
            b"%PDF-1.7\nnot a PDF",
        )
