"""Test riffle.ops.ingest's skip list and where a source's exchanges are kept.

A source on the skip list is not asked and its job's log says so, and a source that is
asked has its exchanges kept where the config says.
"""

import pytest

from riffle import config, exchanges, net
from riffle.ingest.mtgo import trickle as mtgo
from riffle.ingest.remote import cardmarket
from riffle.ops import ingest
from tests.conftest import Served, invoke, online_steps, serve

WHERE = "~/config/riffle/config.toml"
PAGE = "https://example.test/page"


def configure(lines: str) -> None:
    with config.config_path().open("a", encoding="utf-8") as f:
        f.write(lines)


def skipped(source: str) -> str:
    return f"skipped, nothing asked: {source} is on the skip list in {WHERE}"


def test_a_sync_asks_nothing_of_the_sources_on_the_skip_list_and_says_so(
    monkeypatch, tracker, prices_kept
):
    configure('skip = ["scryfall", "goatbots", "manapool", "tcgcsv"]\n')
    calls = []
    online_steps(monkeypatch, calls)
    ingest.refresh(tracker)
    assert ingest.snapshot_prices(tracker, online=True) is None
    # The catalog is loaded from the Scryfall files already kept.
    assert calls == [
        "catalog",
        "mtgjson",
        "mtgjson 90 days",
        "cardmarket",
        "cardkingdom",
    ]
    said = tracker.outcomes()
    assert said["Scryfall"] == ("ok", skipped("scryfall"))
    assert (
        said["GoatBots prices"] == said["GoatBots years"] == ("ok", skipped("goatbots"))
    )
    assert said["Mana Pool prices"] == ("ok", skipped("manapool"))
    assert said["tcgcsv prices"] == ("ok", skipped("tcgcsv"))


@pytest.mark.parametrize(
    ("command", "source", "label", "collector"),
    [
        (("watch", "cardmarket"), "cardmarket", "cardmarket", (cardmarket, "watch")),
        (("mtgo", "trickle"), "mtgo", "mtgo.com", (mtgo, "run_trickle")),
    ],
    ids=["a store's watch", "the trickle"],
)
def test_a_job_for_a_source_on_the_skip_list_asks_nothing_and_says_so(
    monkeypatch, command, source, label, collector
):
    configure(f'skip = ["{source}"]\n')
    monkeypatch.setattr(
        *collector, lambda tracker: pytest.fail("a skipped source was asked")
    )
    result = invoke(*command)
    assert result.exit_code == 0, result.output
    assert f"{label}: {skipped(source)}" in result.output


def test_each_setting_that_can_t_be_used_is_a_warning(tracker):
    configure('skip = ["manpool", "mtgo"]\nexchanges = 5\n')
    ingest.settings(config.load(), tracker)
    assert [(step.label, step.outcome) for step in tracker.steps] == [
        ("setting", ("warn", f"exchanges in {WHERE} is 5, not a folder; none is kept")),
        (
            "setting",
            (
                "warn",
                f"skip in {WHERE} names manpool, not one of cardkingdom, manapool, "
                "cardmarket, tcgcsv, mtgjson, goatbots, scryfall, mtgo; nothing is "
                "skipped for it",
            ),
        ),
    ]


def test_a_job_warns_of_a_skip_list_that_names_no_source_and_still_asks(monkeypatch):
    configure('skip = ["cardmarkt"]\n')
    asked = []
    monkeypatch.setattr(cardmarket, "watch", lambda tracker: asked.append("cardmarket"))
    result = invoke("watch", "cardmarket")
    assert result.exit_code == 0 and asked == ["cardmarket"]
    assert f"setting: skip in {WHERE} names cardmarkt, not one of" in result.output


def test_a_source_that_is_asked_has_its_exchanges_kept_under_its_name(
    monkeypatch, tracker, tmp_path
):
    configure(f'exchanges = "{tmp_path / "kept"}"\n')
    serve(monkeypatch, lambda req: Served(200, "OK", [], b"a page"))
    with ingest.collecting("mtgo", tracker, "mtgo.com") as asked:
        assert asked and net.get(PAGE) == b"a page"
    assert net.get(PAGE) == b"a page"
    (kept,) = exchanges.read(tmp_path / "kept" / "mtgo")
    assert (kept.asked, kept.body.read_bytes()) == (
        PAGE,
        b"a page",
    ) and tracker.steps == []


def test_exchanges_that_can_t_be_kept_fail_a_step_and_not_the_source_s_own(
    monkeypatch, tracker, tmp_path
):
    (tmp_path / "kept").write_text("a file where the folder should be")
    configure(f'exchanges = "{tmp_path / "kept"}"\n')
    serve(monkeypatch, lambda req: Served(200, "OK", [], b"a page"))
    with ingest.collecting("mtgo", tracker, "mtgo.com"):
        assert net.get(PAGE) == net.get(PAGE) == b"a page"
    (step,) = tracker.steps
    assert step.label == "mtgo exchanges" and step.outcome[0] == "fail"
    assert step.outcome[1].startswith(f"2 not kept: {PAGE}: ")
