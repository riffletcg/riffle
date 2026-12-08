"""The move from the earlier system.

It covers parity per feed, readers before collectors, and one step each way.
"""

import tomllib
from datetime import UTC, datetime, timedelta

import pytest

from riffle.jobs import cutover, table
from riffle.jobs.cutover import Evidence, Moved, NotYet, Reader

NOW = datetime(2026, 12, 1, 12, tzinfo=UTC)
DAY = timedelta(days=1)
FEED = "scryfall/bulk/default_cards"


def daily(count: int, until: datetime = NOW) -> tuple[datetime, ...]:
    return tuple(until - DAY * n for n in range(count, 0, -1))


def at_parity(feed: str = FEED, **changed) -> Evidence:
    held = {
        "started": NOW - 30 * DAY,
        "published": daily(40, until=NOW + timedelta(hours=6)),
        "clean": daily(20),
        "seen": frozenset({"new", "not_modified"}),
        "logged": frozenset({"new"}),
        "replayed": True,
    }
    return Evidence(feed, **(held | changed))


READER = Reader("riffle legal", "riffle analysis run", ("catalog",), "legality")
FED = {"catalog": {FEED}}


def test_a_feed_with_14_quiet_days_enough_clean_publishes_and_all_outcomes_at_parity():
    assert cutover.parity(at_parity(), NOW) == []


def test_an_unexplained_difference_restarts_a_feed_s_count():
    waits = cutover.parity(at_parity(differences=(NOW - 3 * DAY,)), NOW)

    assert waits == [
        f"{FEED}: 14 days have not passed since 2026-11-28T12:00:00Z",
        f"{FEED}: 2 clean publishes of the 14 it needs",
    ]


def test_a_feed_needs_14_days_of_publishes_at_its_own_cadence_and_never_under_three():
    weekly = tuple(NOW - 7 * DAY * n for n in range(20, 0, -1))

    assert cutover.parity(at_parity(clean=daily(13)), NOW) == [
        f"{FEED}: 13 clean publishes of the 14 it needs"
    ]
    assert cutover.parity(at_parity(published=weekly, clean=weekly[-3:]), NOW) == []
    assert cutover.parity(at_parity(published=weekly, clean=weekly[-2:]), NOW) == [
        f"{FEED}: 2 clean publishes of the 3 it needs"
    ]


def test_a_feed_waits_until_every_outcome_the_earlier_log_shows_has_been_seen():
    waits = cutover.parity(
        at_parity(logged=frozenset({"new", "throttled", "gone"})), NOW
    )

    assert waits == [f"{FEED}: the outcomes gone, throttled have not been seen"]


def test_a_reader_waits_on_its_command_its_datasets_and_every_feed_it_reads():
    commands = {"riffle analysis run"}

    assert cutover.waiting(READER, FED, {FEED: at_parity()}, commands, NOW) == []
    assert cutover.waiting(READER, FED, {FEED: at_parity()}, set(), NOW) == [
        "riffle analysis run does not exist yet"
    ]
    assert cutover.waiting(READER, {}, {}, commands, NOW) == [
        "the catalog dataset has not been built"
    ]
    assert cutover.waiting(READER, FED, {}, commands, NOW) == [
        f"{FEED}: the shadow has no evidence for it"
    ]


def test_a_collector_waits_until_each_reader_it_feeds_has_moved_and_its_replay_passed():
    evidence = {FEED: at_parity(replayed=False)}

    waits = cutover.blocking("scryfall", Moved(), FED, evidence, [READER])
    ready = cutover.blocking(
        "scryfall", Moved({READER.name: NOW}), FED, {FEED: at_parity()}, [READER]
    )

    assert waits == [
        "riffle legal reads catalog and has not moved",
        f"{FEED}: its offline replay has not passed",
    ]
    assert ready == []
    assert cutover.blocking("tcgcsv", Moved(), {}, {}, [READER]) == [
        "the shadow has no evidence for any feed of tcgcsv"
    ]


def test_every_reader_s_move_is_recorded_once_it_waits_on_nothing(tmp_path):
    with pytest.raises(NotYet, match="riffle legal cannot move yet"):
        cutover.move_reader(READER, FED, {}, {READER.command}, NOW, tmp_path)

    cutover.move_reader(
        READER, FED, {FEED: at_parity()}, {READER.command}, NOW, tmp_path
    )

    assert cutover.read(tmp_path) == Moved({"riffle legal": NOW})


def moved_readers(root) -> None:
    cutover.write(Moved({each.name: NOW for each in cutover.READERS}), root)


def test_a_collector_moves_in_one_step_onto_the_skip_list_and_into_the_installed_jobs(
    tmp_path,
):
    config = tmp_path / "config.toml"
    config.write_text(
        'vault = "~/notes"\nskip = ["mtgo"]\n\n[jobs]\nbackup = "b2"\n',
        encoding="utf-8",
    )
    moved_readers(tmp_path)
    installed = []

    cutover.move_collector(
        "scryfall", FED, {FEED: at_parity()}, config, installed.append, NOW, tmp_path
    )

    held = tomllib.loads(config.read_text(encoding="utf-8"))
    assert (
        held["skip"] == ["mtgo", "scryfall"]
        and held["vault"] == "~/notes"
        and held["jobs"] == {"backup": "b2"}
    )
    assert installed[0].collectors == {"scryfall": NOW}
    assert cutover.read(tmp_path).collectors == {"scryfall": NOW}


def test_a_step_whose_install_fails_leaves_the_skip_list_and_the_record_as_they_were(
    tmp_path,
):
    config = tmp_path / "config.toml"
    config.write_text("skip = [\n  'mtgo',\n]\n", encoding="utf-8")
    moved_readers(tmp_path)

    def refused(_moved):
        raise OSError("the scheduler refused the unit")

    with pytest.raises(OSError, match="the scheduler refused the unit"):
        cutover.move_collector(
            "scryfall", FED, {FEED: at_parity()}, config, refused, NOW, tmp_path
        )

    assert config.read_text(encoding="utf-8") == "skip = [\n  'mtgo',\n]\n"
    assert cutover.read(tmp_path).collectors == {}


def test_a_collector_is_not_moved_inside_a_feed_s_publish_window(tmp_path):
    moved_readers(tmp_path)
    near = at_parity(published=daily(40, until=NOW - timedelta(minutes=30)))

    with pytest.raises(NotYet, match="a publish is expected at 2026-12-01T11:30:00Z"):
        cutover.move_collector(
            "scryfall",
            FED,
            {FEED: near},
            tmp_path / "config.toml",
            print,
            NOW,
            tmp_path,
        )


def test_the_way_back_takes_the_source_off_the_skip_list_and_records_the_gap(tmp_path):
    config = tmp_path / "config.toml"
    moved_readers(tmp_path)
    cutover.move_collector(
        "scryfall", FED, {FEED: at_parity()}, config, lambda _m: None, NOW, tmp_path
    )
    installed = []

    cutover.back("scryfall", config, installed.append, NOW + DAY, tmp_path)

    assert tomllib.loads(config.read_text(encoding="utf-8"))["skip"] == []
    assert installed[0].collectors == {}
    assert cutover.read(tmp_path).gaps == [
        {
            "source": "scryfall",
            "from": "2026-12-01T12:00:00Z",
            "to": "2026-12-02T12:00:00Z",
        }
    ]
    with pytest.raises(NotYet):
        cutover.back("scryfall", config, installed.append, NOW, tmp_path)


def test_while_a_move_is_under_way_only_moved_sources_have_their_collector_installed():
    held = table.read(None)

    during = cutover.collecting(held, Moved(collectors={"scryfall": NOW}))

    assert cutover.collecting(held, None) is held
    collectors = {name for name in during.jobs if name.startswith("collect-")}
    assert collectors == {"collect-scryfall"}
    assert (
        set(held.jobs) - set(during.jobs)
        == {n for n in held.jobs if n.startswith("collect-")} - collectors
    )


def test_the_evidence_the_shadow_writes_is_read_back(tmp_path):
    folder = tmp_path / "cutover"
    folder.mkdir()
    (folder / cutover.EVIDENCE).write_text(
        '[{"feed": "tcgcsv/prices", "started": "2026-11-01T00:00:00Z", "clean": '
        '["2026-11-02T00:00:00Z"], "seen": ["new"], "replayed": true}]',
        encoding="utf-8",
    )

    held = cutover.evidence(tmp_path)["tcgcsv/prices"]

    assert (
        held.source == "tcgcsv"
        and held.replayed
        and held.clean == (datetime(2026, 11, 2, tzinfo=UTC),)
    )
    assert cutover.evidence(tmp_path / "none") == {}
