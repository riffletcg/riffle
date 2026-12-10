"""The legality table read back: a status by name, the whole table, and a comparison."""

import pytest

from riffle import build, curation
from riffle.analysis import legality as todays
from riffle.common.errors import Unreadable
from tests.build.support import KEY, RECORDED, printings, recorded

BUILT = {
    "sol": {"commander": "legal", "vintage": "restricted"},
    "bolt": {"commander": "legal"},
}


@pytest.fixture(scope="module")
def built():
    """A data directory with one build of the recorded bulk file."""
    return recorded()[0]


def test_the_answer_key_is_read_from_the_recorded_file_and_holds_each_kind_of_answer():
    answers = build.answers(KEY)

    assert f'file = "{RECORDED.name}"' in KEY.read_text(encoding="utf-8")
    assert {"banned", "restricted", "unknown"} <= {answer.status for answer in answers}
    assert build.Answer("Sol Ring", "EDH", "legal") in answers


def test_every_answer_in_the_key_is_what_the_table_says(built):
    for answer in build.answers(KEY):
        assert build.status(answer.card, answer.format, root=built) == answer.status, (
            answer
        )


def test_a_status_is_asked_by_name_in_any_case_and_by_any_name_the_format_has(built):
    assert build.status(" sol ring ", "Duel Commander", root=built) == "banned"
    assert build.status("SOL RING", "pauper_edh", root=built) == "not_legal"
    assert (
        build.status("Sol Ring", "commander", recorded()[1].id, root=built) == "legal"
    )
    assert build.status("Sol Ring", "", root=built) == "unknown"


def test_the_whole_table_is_read_by_each_cards_id_at_the_source_that_names_it(built):
    served: dict[str, list[dict[str, str]]] = {}
    for card in printings():
        # A reversible printing names its card on its faces.
        oracle = card.get("oracle_id") or card["card_faces"][0]["oracle_id"]
        served.setdefault(oracle, []).append(card["legalities"])

    found = build.statuses(root=built)

    assert set(found) == set(served)
    for card, said in found.items():
        assert set(said) == set(served[card][0]) & set(curation.formats("mtg")), card
        for fmt, status in said.items():
            assert status in {each[fmt] for each in served[card]}, (card, fmt)


def test_the_builds_other_names_for_formats_are_the_ones_todays_code_knows():
    curated = {
        alias: code
        for code, each in curation.formats("mtg").items()
        for alias in each.aliases
    }

    assert curated == todays.ALIASES
    assert all(build.squeezed(alias) == alias for alias in curated)


@pytest.mark.parametrize(
    "typed", ["Pauper Commander", "pauper-commander", " PAUPER_commander "]
)
def test_a_format_is_keyed_in_lower_case_without_its_separators(typed):
    assert build.squeezed(typed) == "paupercommander"


def test_two_tables_that_say_the_same_compare_clean():
    found = build.compare(BUILT, {card: dict(said) for card, said in BUILT.items()})

    assert found.ok
    assert found.compared == 3


def test_a_card_one_side_lacks_is_counted_apart_from_a_format_it_lacks():
    today = BUILT | {
        "crow": {"modern": "legal"},
        "sol": BUILT["sol"] | {"oldschool": "legal"},
    }

    found = build.compare(BUILT, today)

    assert (found.missing_cards, found.missing_formats) == (
        ("crow",),
        (("sol", "oldschool"),),
    )
    assert (found.extra_cards, found.extra_formats, found.changed) == ((), (), ())
    assert not found.ok


def test_what_only_the_table_has_is_extra_and_a_different_status_is_changed():
    today = {"sol": {"commander": "banned"}}

    found = build.compare(BUILT, today)

    assert (found.extra_cards, found.extra_formats) == (
        ("bolt",),
        (("sol", "vintage"),),
    )
    assert found.changed == (("sol", "commander", "banned", "legal"),)
    assert found.compared == 1


def test_a_card_with_no_status_anywhere_is_on_neither_side():
    assert build.compare(BUILT | {"token": {}}, BUILT).ok
    assert build.compare(BUILT, BUILT | {"token": {}}).ok


@pytest.mark.parametrize(
    "text", ["", "answers = 3\n", '[[answers]]\ncard = "Sol Ring"\n', "not toml ["]
)
def test_a_file_that_is_no_answer_key_is_said_to_be_unreadable(tmp_path, text):
    path = tmp_path / "key.toml"
    path.write_text(text, encoding="utf-8")

    with pytest.raises(Unreadable, match="it is not an answer key"):
        build.answers(path)
    with pytest.raises(Unreadable, match="it is not an answer key"):
        build.answers(tmp_path / "none.toml")
