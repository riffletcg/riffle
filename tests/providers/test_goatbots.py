import io
import zipfile
from datetime import UTC, datetime, timedelta

import pytest

from riffle.sources import Outcome, Stamp
from riffle.sources.state import Empties, State
from tests.providers import support
from tests.providers.support import NOW, Site, Store, build, feed

FIRST = "https://www.goatbots.com/download/prices"
SECOND = "https://www.goatbots.com/download"
URL = f"{FIRST}/price-history.zip"


def zipped(files: dict[str, bytes]) -> bytes:
    held = io.BytesIO()
    with zipfile.ZipFile(held, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, content in files.items():
            archive.writestr(name, content)
    return held.getvalue()


WHOLE = zipped({"price-history-2026-12-02.txt": b'{"1001": 0.5, "1002": 12.25}'})


def fetch(page, name="price-history", url=URL, now=NOW):
    source = build("goatbots", Site({url: page}), now=now)
    return source.fetch(feed(source, name))


@pytest.mark.parametrize("case", support.SHARED)
def test_the_days_prices_come_to_each_outcome_every_source_shares(case):
    support.shared(case, "goatbots", lambda source: feed(source, "price-history"), WHOLE)


def test_the_days_price_file_is_a_list_stamped_by_the_day_in_its_name():
    fetched = fetch(WHOLE)

    assert fetched.outcome is Outcome.LIST
    assert fetched.stamp == Stamp(datetime(2026, 12, 2, tzinfo=UTC), "the price file's name")


def test_a_price_file_that_holds_nothing_is_empty():
    fetched = fetch(zipped({"price-history-2026-12-02.txt": b"{}"}))

    assert fetched.outcome is Outcome.EMPTY
    assert fetched.detail == "price-history-2026-12-02.txt holds nothing"


@pytest.mark.parametrize(
    ("body", "why"),
    [
        (b"<html>busy</html>", "it is not a zip"),
        (zipped({"readme.txt": b"hello"}), "it holds no price file, only readme.txt"),
        (zipped({"price-history-2026-12-02.txt": b"\0" * (300 << 20)}), "past the limit"),
    ],
)
def test_a_zip_that_is_not_what_it_should_be_is_partial_and_says_why(body, why):
    fetched = fetch(body)

    assert fetched.outcome is Outcome.PARTIAL
    assert why in fetched.detail


def test_a_zip_with_several_price_files_is_stamped_by_the_newest_and_says_so():
    days = {f"price-history-2026-12-0{day}.txt": b'{"1": 1}' for day in (1, 2)}

    fetched = fetch(zipped(days))

    assert fetched.stamp.at == datetime(2026, 12, 2, tzinfo=UTC)
    assert "2 price files" in fetched.detail


def test_the_card_definitions_are_a_list_when_the_zip_holds_them():
    url = f"{FIRST}/card-definitions.zip"

    assert (
        fetch(zipped({"card-definitions.txt": b'{"1": {"name": "Island"}}'}), "card-definitions", url).outcome
        is Outcome.LIST
    )
    assert fetch(zipped({"other.txt": b"{}"}), "card-definitions", url).outcome is Outcome.PARTIAL


def test_after_the_source_says_a_file_is_not_in_one_folder_the_next_request_tries_the_other():
    site = Site({f"{SECOND}/price-history.zip": WHOLE})
    source = build("goatbots", site)

    first = source.fetch(feed(source, "price-history"))
    second = source.fetch(feed(source, "price-history"))

    assert first.outcome is Outcome.EMPTY
    assert second.outcome is Outcome.LIST
    assert site.urls == [URL, f"{SECOND}/price-history.zip"]


def test_years_are_asked_back_to_the_first_the_source_has_no_archive_for():
    state = State(empties={"price-history/2023": Empties("HTTP 404", NOW, NOW)})

    names = [listed.name for listed in build("goatbots", Site(), state=state).feeds()]

    assert names == [
        "price-history",
        "card-definitions",
        *(f"price-history/{year}" for year in (2026, 2025, 2024, 2023)),
    ]
    assert build("goatbots", Site()).feeds()[-1].name == "price-history/2012"


def test_a_year_kept_to_its_last_day_is_not_asked_again_and_another_is_asked_now_and_then():
    store = Store().keep("price-history/2025", made=datetime(2025, 12, 31, tzinfo=UTC))
    store.keep("price-history/2024", made=datetime(2024, 11, 30, tzinfo=UTC), asked=NOW - timedelta(days=2))
    store.keep("price-history/2026", made=datetime(2026, 11, 20, tzinfo=UTC), asked=NOW - timedelta(days=8))
    source = build("goatbots", Site(), store)

    assert not source.check(feed(source, "price-history/2025")).new
    assert not source.check(feed(source, "price-history/2024")).new
    assert source.check(feed(source, "price-history/2026")).new


def test_a_years_archive_is_stamped_by_its_newest_day_and_one_that_ends_early_says_so():
    year = zipped({f"price-history-2025-11-{day:02d}.txt": b'{"1": 1}' for day in (1, 2, 3)})
    url = f"{FIRST}/price-history-2025.zip"

    fetched = fetch(year, "price-history/2025", url)
    wrong = fetch(zipped({"price-history-2024-01-01.txt": b"{}"}), "price-history/2025", url)

    assert fetched.outcome is Outcome.LIST
    assert fetched.stamp.at == datetime(2025, 11, 3, tzinfo=UTC)
    assert "ends at 2025-11-03" in fetched.detail
    assert wrong.outcome is Outcome.PARTIAL
    assert wrong.detail == "it holds no price file of 2025"
