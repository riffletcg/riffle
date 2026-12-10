"""Two publishers' rules documents, built from two days of their files.

They are released for the website.
"""

import csv
from datetime import date, timedelta
from functools import cache
from pathlib import Path

from riffle import build
from riffle.build import Build, identity
from riffle.releases import staging
from tests.build import rules
from tests.build.support import copied
from tests.build.test_golden import built as built_apart
from tests.providers.support import NOW
from tests.unit.releases.support import attempts, curated, tagged

COMPREHENSIVE, TOURNAMENT = (
    "documents/comprehensive-rules",
    "documents/tournament-rules",
)
REGISTER = {
    "wizards": {
        "source": "wizards",
        "id": "wizards-2026-12-07",
        "redistribute": "yes",
        "text_released": True,
    },
    "legendstory": {
        "source": "legendstory",
        "id": "legendstory-2026-12-07",
        "redistribute": "yes",
    },
}
"""A register that releases Magic's rules text and Flesh and Blood's headings only."""
WEBSITE = {
    "documents": [
        "document_id", "game_id", "kind", "title", "version", "edition_id",
        "published_at", "effective_from", "url", "capture_sha256", "text_released",
        "updated_at",
    ],
    "document_sections": [
        "document_id", "section", "game_id", "heading", "text", "spoken_text",
        "updated_at",
    ],
    "rules_editions": [
        "edition_id", "game_id", "kind", "name", "valid_from", "valid_to",
        "valid_from_basis", "document_id", "recorded_at", "updated_at",
    ],
    "rules_questions": [
        "question_id", "game_id", "question", "answer", "source_kind", "source_ref",
        "edition_id", "valid_from", "valid_to", "updated_at",
    ],
}  # fmt: skip
"""The columns of each rules table the website's fixture holds.

The fixture is web/tests/fixtures/rules.ts."""


@cache
def made() -> tuple[Path, Build]:
    """Build the two days' store once a test run; tests read it and change nothing."""
    root = copied(rules.STORE, "riffle-rules-")
    return root, build.build(root=root, clock=lambda: NOW)


def rows(table: str, **having) -> list[dict]:
    root, done = made()
    held = build.read(done.id, "catalog", table, root=root).to_pylist()
    return [
        row
        for row in held
        if all(row[column] == value for column, value in having.items())
    ]


def document(game: str, feed: str, version: str) -> str:
    return identity.derive("rules_document", f"{game}:{feed}:{version}")


def test_each_document_version_is_one_row_dated_by_what_it_says_and_its_first_capture():
    found = {
        (row["game_id"], row["kind"], row["version"]): row for row in rows("documents")
    }

    assert sorted(found) == [
        ("fab", "comprehensive_rules", "2.4.0"),
        ("mtg", "comprehensive_rules", "2026-11-14"),
        ("mtg", "comprehensive_rules", "2026-12-12"),
        ("mtg", "tournament_rules", "2026-11-18"),
    ]
    newer = found["mtg", "comprehensive_rules", "2026-12-12"]
    assert newer["document_id"] == document("mtg", COMPREHENSIVE, "2026-12-12")
    assert (newer["published_at"], newer["effective_from"]) == (
        date(2026, 12, 2),
        date(2026, 12, 12),
    )
    assert newer["url"] == f"{rules.WIZARDS}/MagicCompRules%2020261212.txt"
    assert (newer["source"], newer["text_released"]) == ("wizards", True)
    assert found["mtg", "tournament_rules", "2026-11-18"]["text_released"] is False
    assert found["fab", "comprehensive_rules", "2.4.0"]["effective_from"] == date(
        2026, 10, 10
    )


def test_a_text_documents_sections_keep_numbering_order_and_text_a_pdfs_only_headings():
    newer = document("mtg", COMPREHENSIVE, "2026-12-12")
    pdf = document("mtg", TOURNAMENT, "2026-11-18")

    assert [
        (row["section"], row["heading"], row["position"])
        for row in rows("document_sections", document_id=pdf)
    ] == [
        ("1", "Arriving", 2),
        ("1.1", "Late arrivals", 3),
        ("1.2", "Tea breaks", 4),
        ("2", "Leaving", 5),
        ("2.1", "Early departures", 6),
        ("Introduction", "", 1),
    ]
    assert all(
        row["text"] is None for row in rows("document_sections", document_id=pdf)
    )
    (added,) = rows("document_sections", document_id=newer, section="101.3")
    assert (added["heading"], added["text"], added["position"]) == (
        "",
        "A teapot may be refilled once each turn.",
        8,
    )
    assert (
        rows(
            "document_sections",
            document_id=document("mtg", COMPREHENSIVE, "2026-11-14"),
            section="101.3",
        )
        == []
    )


def test_a_glossary_term_points_at_its_cited_rule_else_the_section_it_heads_or_none():
    older = document("mtg", COMPREHENSIVE, "2026-11-14")

    assert {
        row["term"]: row["section"] for row in rows("glossary_terms", document_id=older)
    } == {
        "Biscuit": "101.2",
        "Teapots": "101",
        "Kettle": None,
        "Steeping": "702.1",
    }


def test_a_glossary_term_is_a_keyword_when_its_defining_section_is_a_keyword_rule():
    older = document("mtg", COMPREHENSIVE, "2026-11-14")

    found = {
        row["term"]
        for row in rows("glossary_terms", document_id=older)
        if row["keyword"]
    }

    assert found == {"Steeping"}


def test_each_comprehensive_rules_version_is_an_edition_that_holds_until_the_next():
    editions = sorted(
        rows("rules_editions", game_id="mtg"), key=lambda row: row["valid_from"]
    )
    documents = {
        row["document_id"]: row["edition_id"]
        for row in rows("documents", kind="comprehensive_rules")
    }

    assert [
        (row["valid_from"], row["valid_to"], row["valid_from_basis"])
        for row in editions
    ] == [
        (date(2026, 11, 14), date(2026, 12, 12), "announced"),
        (date(2026, 12, 12), None, "announced"),
    ]
    assert all(documents[row["document_id"]] == row["edition_id"] for row in editions)
    assert editions[0]["name"] == "Comprehensive Rules 2026-11-14"


def test_every_document_gave_sections_so_no_gate_found_one_unread():
    _root, done = made()

    assert [
        each.gate
        for each in done.quality["catalog"].findings
        if each.gate == "document_unread"
    ] == []


def test_two_builds_in_fresh_processes_are_the_build_in_this_process():
    _root, done = made()
    here = [
        [each.dataset, each.table, each.rows, each.sha256, each.content_sha256]
        for each in done.tables
    ]

    assert built_apart(NOW, rules.STORE) == here


def test_a_release_has_the_websites_columns_and_text_only_where_the_register_allows(
    tmp_path,
):
    root = copied(rules.STORE, "riffle-rules-release-")
    which = tagged(root, ["catalog"], clock=lambda: rules.SECOND + timedelta(hours=1))

    (staged,) = staging.stage(
        which,
        "catalog",
        attempts=attempts(root),
        root=root,
        curated=curated(tmp_path / "curation", "catalog"),
        register=REGISTER,
    ).staged

    read = {}
    for table, columns in WEBSITE.items():
        with (staged.path / f"{table}.csv").open(newline="", encoding="utf-8") as held:
            read[table] = list(csv.DictReader(held))
        assert set(columns) <= set(read[table][0] if read[table] else columns), table
    released = {row["version"]: row["text_released"] for row in read["documents"]}
    assert released == {
        "2026-11-14": "true",
        "2026-12-12": "true",
        "2026-11-18": "false",
        "2.4.0": "false",
    }
    newer = document("mtg", COMPREHENSIVE, "2026-12-12")
    said = {
        row["section"]: row
        for row in read["document_sections"]
        if row["document_id"] == newer
    }
    assert said["101.2"]["text"] == "Pay {T} to draw a biscuit."
    assert (said["101"]["heading"], said["101"]["text"]) == ("Teapots", "")
    assert {row["effective_from"] for row in read["documents"]} == {
        "2026-11-14",
        "2026-12-12",
        "2026-11-18",
        "2026-10-10",
    }
