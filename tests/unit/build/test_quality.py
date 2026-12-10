"""The quality hold: what each test's result makes of its gate, dataset by dataset."""

import pytest

from riffle import build
from riffle.build import quality
from riffle.build.project import Check, Result
from riffle.curation import Gate

GATES = {
    "duplicate_keys": Gate("duplicate_keys", "uniqueness", "hold", 0),
    "feed_stale": Gate("feed_stale", "timeliness", "warn"),
}
CHECKS = {
    "unique": Check("unique", "key_is_unique_items", "duplicate_keys", ("catalog",)),
    "stale": Check("stale", "feed_stale", "feed_stale", ("catalog", "market")),
    "prices": Check("prices", "key_is_unique_prices", "duplicate_keys", ("market",)),
}


def judged(**statuses: str):
    results = [
        Result(name, status, 2 if status == "fail" else 0, "")
        for name, status in statuses.items()
    ]
    return quality.judge(("catalog", "market"), CHECKS, results, GATES)


def test_a_dataset_whose_tests_all_pass_is_not_held():
    found = judged(unique="pass", stale="pass", prices="pass")

    assert (found["catalog"].tests, found["market"].tests) == (2, 2)
    assert not found["catalog"].held and not found["market"].held
    assert found["catalog"].written() == {"tests": 2, "findings": [], "held": False}


def test_a_failed_gate_at_hold_holds_the_datasets_its_test_guards_and_no_other():
    found = judged(unique="fail", stale="pass", prices="pass")

    assert found["catalog"].held and not found["market"].held
    assert found["catalog"].findings == (
        build.Finding(
            "key_is_unique_items", "duplicate_keys", "uniqueness", "hold", 2, ""
        ),
    )


def test_a_failed_gate_at_warn_is_said_for_every_dataset_it_guards_and_holds_none():
    found = judged(unique="pass", stale="fail", prices="pass")

    assert [each.gate for each in found["catalog"].findings] == ["feed_stale"]
    assert [each.level for each in found["market"].findings] == ["warn"]
    assert not found["catalog"].held and not found["market"].held


def test_a_test_that_guards_only_datasets_not_being_built_is_not_counted():
    results = [Result("prices", "fail", 1, "")]

    found = quality.judge(("catalog",), CHECKS, results, GATES)

    assert found == {"catalog": build.Judged("catalog", 0, ())}


def test_a_test_that_could_not_run_fails_the_build():
    with pytest.raises(build.Failed) as failed:
        quality.judge(
            ("catalog",),
            CHECKS,
            [Result("unique", "error", 0, "no such column")],
            GATES,
        )

    assert (
        str(failed.value)
        == "the test key_is_unique_items could not run (error): no such column"
    )


@pytest.mark.parametrize(
    ("gate", "named"), [("price_moved", "price_moved"), ("", "none")]
)
def test_a_test_of_no_gate_curation_has_fails_the_build(gate, named):
    checks = {"odd": Check("odd", "odd_test", gate, ("catalog",))}

    with pytest.raises(build.Failed) as failed:
        quality.judge(("catalog",), checks, [Result("odd", "pass", 0, "")], GATES)

    assert (
        str(failed.value)
        == f"the test odd_test belongs to the gate {named}, which curation has not"
    )


def test_a_test_that_guards_no_dataset_fails_the_build_so_no_finding_is_dropped():
    checks = {"loose": Check("loose", "present_stg_prices_name", "duplicate_keys", ())}

    with pytest.raises(build.Failed) as failed:
        quality.judge(("catalog",), checks, [Result("loose", "pass", 0, "")], GATES)

    assert str(failed.value) == (
        "the test present_stg_prices_name guards no dataset, so nothing would be held "
        "on it"
    )
