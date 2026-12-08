"""Test store price lists: every list Card Kingdom and Mana Pool publish.

Each is asked for once a run and kept whole or as a difference (riffle.runs), with every
check logged.
"""

import gzip
import hashlib
import json
import time
from datetime import UTC, datetime, timedelta
from pathlib import Path

import pytest

from riffle import exchanges, locks, net, runs
from riffle.cli._common import _complete_store
from riffle.common import hashing
from riffle.ingest.remote import _empties as empties
from riffle.ingest.remote import pricelists
from riffle.watch import watching
from tests.conftest import Served, invoke, serve
from tests.ingest.remote.conftest import Source, logged

AT = datetime(2026, 9, 27, 20, 51, 50, tzinfo=UTC)  # 13:51 in Seattle
SINGLES, SEALED = pricelists.CARD_KINGDOM


def ck(
    rows: int = 40, made: str | None = "2026-09-27 13:08:38", price: str = "0.39"
) -> bytes:
    data = [
        {
            "id": n,
            "sku": f"4ED-{n}",
            "scryfall_id": "a363bc91-6c1b-4bd2-b4c6-3a1a7e1d6e5e",
            "is_foil": "false",
            "price_retail": price if n % 7 == 0 else "0.39",
            "qty_retail": 12,
            "condition_values": {
                "nm_price": "0.39",
                "nm_qty": 2,
                "ex_price": "0.31",
                "ex_qty": 8,
            },
        }
        for n in range(rows)
    ]
    meta = {"base_url": "https://www.cardkingdom.com/"}
    if made is not None:
        meta = {"created_at": made, **meta}
    return json.dumps({"meta": meta, "data": data}).encode()


def mp(as_of: str = "2026-09-27T20:23:47.529Z") -> bytes:
    rows = [
        {"scryfall_id": f"s{n}", "price_cents": 180 + n, "price_cents_nm": 218}
        for n in range(40)
    ]
    return json.dumps({"meta": {"as_of": as_of}, "data": rows}).encode()


class Store(Source):
    """The stores: an ETag per url for a store that sends them, with every answer."""

    def __init__(
        self,
        answers: dict[str, bytes | Exception | None],
        tags: dict[str, str] | None = None,
    ):
        super().__init__(answers)
        self.tags, self.tag_known = tags or {}, True

    def tag(self, url: str, body: bytes) -> str | None:
        return self.tags.get(url)


def answers(**overrides) -> dict[str, bytes | Exception | None]:
    found: dict[str, bytes | Exception | None] = {SINGLES.url: ck(), SEALED.url: ck(5)}
    found.update(overrides)
    return found


def run(
    store: Store, tracker=None, at: datetime = AT, lists=pricelists.CARD_KINGDOM
) -> pricelists.Watch:
    if tracker is None:
        return pricelists.watch(lists, fetch=store.fetch_new, clock=lambda: at)
    return pricelists.watch(
        lists, fetch=store.fetch_new, tracker=tracker, clock=lambda: at
    )


def kept(data_dir, store: str = "cardkingdom", name: str = "singles") -> dict:
    return runs.kept(data_dir / store / "lists" / name)


def checks(store: str = "cardkingdom") -> list[dict]:
    """Return the store's log, without how long each check took (seconds)."""
    return [
        {k: v for k, v in entry.items() if k != "seconds"} for entry in logged(store)
    ]


def test_the_first_list_is_kept_whole_as_its_run_s_base(data_dir, tracker):
    res = run(Store(answers()), tracker)
    assert (
        res.kept == ["Card Kingdom singles", "Card Kingdom sealed"] and not res.failed
    )
    (path,) = kept(data_dir).values()
    assert path.relative_to(data_dir).as_posix() == (
        "cardkingdom/lists/singles/2026-09-27T200838Z/2026-09-27T200838Z.json.zst"
    )
    assert (
        runs.rebuild(path) == ck() and runs.rebuild(runs.copies(path.parent)[1]) == ck()
    )
    size, whole = watching.size(path.stat().st_size), watching.size(len(ck()))
    # 13:08:38 Pacific is 20:08 UTC; the job log (not a terminal) shows UTC
    assert tracker.outcomes()["Card Kingdom singles"] == (
        "ok",
        f"kept the list made 2026-09-27 20:08 UTC, {whole}: a new run, {size} kept "
        "twice",
    )
    assert tracker.steps[0].unit == "bytes" and tracker.steps[0].updates == [
        (len(ck()), None)
    ]


def test_a_list_made_later_is_kept_as_a_difference(data_dir, tracker):
    run(Store(answers()))
    later = ck(made="2026-09-27 16:08:38", price="0.41")
    res = run(
        Store(answers(**{SINGLES.url: later})), tracker, at=AT + timedelta(hours=3)
    )
    assert res.kept == ["Card Kingdom singles"] and res.same == ["Card Kingdom sealed"]
    path = kept(data_dir)["2026-09-27T230838Z"]
    assert path.name.endswith(".diff.zst") and runs.rebuild(path) == later
    assert tracker.outcomes()["Card Kingdom singles"] == (
        "ok",
        f"kept the list made 2026-09-27 23:08 UTC, {watching.size(len(later))}: "
        f"a difference of {watching.size(path.stat().st_size)}",
    )


def test_a_list_already_kept_is_hung_up_on(data_dir, tracker):
    run(Store(answers()))
    res = run(Store(answers()), tracker, at=AT + timedelta(minutes=5))
    assert res.same == ["Card Kingdom singles", "Card Kingdom sealed"] and not res.kept
    assert tracker.outcomes()["Card Kingdom singles"] == (
        "ok",
        "have the list made 2026-09-27 20:08 UTC",
    )
    assert len(kept(data_dir)) == 1
    assert checks()[-2:] == [
        {
            "at": "2026-09-27T205650Z",
            "list": "singles",
            "result": "known",
            "made": "2026-09-27T200838Z",
        },
        {
            "at": "2026-09-27T205650Z",
            "list": "sealed",
            "result": "known",
            "made": "2026-09-27T200838Z",
        },
    ]


def test_every_list_kept_is_logged_with_its_hashes(data_dir):
    run(Store(answers()))
    entry = checks()[0]
    path = kept(data_dir)["2026-09-27T200838Z"]
    assert entry == {
        "at": "2026-09-27T205150Z",
        "list": "singles",
        "result": "kept",
        "made": "2026-09-27T200838Z",
        "kind": "base",
        "file": path.relative_to(data_dir).as_posix(),
        "size": len(ck()),
        "stored": 2 * path.stat().st_size,
        "sha256": hashing.sha256(ck()),
        "file_sha256": runs.file_sha256(path),
    }
    assert (
        "seconds" in watching.entries("cardkingdom")[0]
    )  # how long it took, as every watched store logs


def test_mana_pool_s_etag_is_sent_and_a_304_asks_nothing_more(data_dir, tracker):
    urls = {plist.url: mp() for plist in pricelists.MANA_POOL}
    tags = {url: f'"{n}"' for n, url in enumerate(urls)}
    first = Store(urls, tags)
    assert run(first, lists=pricelists.MANA_POOL).kept == [
        "Mana Pool singles",
        "Mana Pool variants",
        "Mana Pool sealed",
    ]
    assert first.sent == [(url, None) for url in urls]
    again = Store(urls, tags)
    res = run(again, tracker, lists=pricelists.MANA_POOL)
    assert again.sent == list(tags.items()) and len(res.same) == 3
    assert tracker.outcomes()["Mana Pool singles"] == (
        "ok",
        "no new list since the last one kept",
    )
    assert checks("manapool")[-1] == {
        "at": "2026-09-27T205150Z",
        "list": "sealed",
        "result": "unchanged",
    }
    assert sorted(p.name for p in (data_dir / "manapool" / "lists").iterdir()) == [
        "sealed",
        "singles",
        "variants",
    ]


def test_an_etag_is_kept_only_once_its_list_is():
    url = pricelists.MANA_POOL[0].url
    unstamped = json.dumps({"meta": {}, "data": [{"a": 1}]}).encode()
    run(Store({url: unstamped}, {url: '"1"'}), lists=pricelists.MANA_POOL[:1])
    again = Store({url: mp()}, {url: '"1"'})
    assert run(again, lists=pricelists.MANA_POOL[:1]).kept == ["Mana Pool singles"]
    assert again.sent == [
        (url, None)
    ]  # the unstamped list's ETag wasn't kept, so it's asked whole


def test_an_unreadable_etag_file_is_no_etags(data_dir):
    (data_dir / "manapool").mkdir(parents=True)
    (data_dir / "manapool" / "watch-etags.json").write_text("{not json")
    url = pricelists.MANA_POOL[0].url
    assert run(
        Store({url: mp()}, {url: '"1"'}), lists=pricelists.MANA_POOL[:1]
    ).kept == ["Mana Pool singles"]


@pytest.mark.parametrize(
    "body",
    [b'{"meta": {"created_at": "2026-09-27 13:08:38"}, "data": []}', b'{"data": null}'],
)
def test_an_empty_list_keeps_nothing_and_is_asked_again(data_dir, tracker, body):
    res = run(Store(answers(**{SINGLES.url: body})), tracker)
    assert res.empty == ["Card Kingdom singles"] and res.kept == ["Card Kingdom sealed"]
    assert tracker.outcomes()["Card Kingdom singles"] == (
        "ok",
        "empty list, nothing kept; asked again next run",
    )
    assert kept(data_dir) == {}
    store = Store(answers(**{SINGLES.url: body}))
    run(store)
    assert [url for url, _ in store.sent] == [SINGLES.url, SEALED.url]
    assert checks()[0]["result"] == "empty"


def test_a_list_empty_for_a_day_is_a_warning_and_still_asked(data_dir, tracker):
    empty = b'{"data": []}'
    for minutes in (0, 5, 24 * 60 - 5):
        run(
            Store(answers(**{SINGLES.url: empty})),
            tracker,
            at=AT + timedelta(minutes=minutes),
        )
        assert tracker.outcomes()["Card Kingdom singles"] == (
            "ok",
            "empty list, nothing kept; asked again next run",
        )
    run(Store(answers(**{SINGLES.url: empty})), tracker, at=AT + timedelta(days=1))
    assert tracker.outcomes()["Card Kingdom singles"] == (
        "warn",
        "empty list since 2026-09-27 (4 runs in a row); asked again every run",
    )
    run(Store(answers()), at=AT + timedelta(days=1, minutes=5))
    saved = json.loads((data_dir / "cardkingdom" / "empty-answers.json").read_text())
    assert saved == {"version": 1, "data": {}}  # rows again: forgotten


def test_each_store_counts_its_empty_answers_in_a_file_of_its_own(data_dir):
    empties.record("cardkingdom/singles", "empty list", AT)
    empties.record("manapool/variants", "empty list", AT)
    for store, name in (("cardkingdom", "singles"), ("manapool", "variants")):
        saved = json.loads((data_dir / store / "empty-answers.json").read_text())
        assert list(saved["data"]) == [name] and saved["version"] == 1
    assert not (data_dir / "empty-answers.json").exists()


def test_the_counts_once_shared_by_every_store_carry_on_in_each_store_s_own(data_dir):
    first = {
        "what": "empty list",
        "first": "2026-09-21T20:00:00+00:00",
        "last": "",
        "runs": 6,
    }
    shared = {"cardkingdom/singles": first, "manapool/sealed": first}
    data_dir.mkdir(parents=True, exist_ok=True)
    (data_dir / "empty-answers.json").write_text(json.dumps(shared))
    assert empties.record("cardkingdom/singles", "empty list", AT).runs == 7
    assert empties.record("manapool/sealed", "empty list", AT).runs == 7
    assert (
        json.loads((data_dir / "empty-answers.json").read_text()) == shared
    )  # left as it was


def test_a_count_of_empty_answers_that_can_t_be_read_is_set_aside_and_counting_restarts(
    data_dir, caplog
):
    (data_dir / "cardkingdom").mkdir(parents=True)
    (data_dir / "cardkingdom" / "empty-answers.json").write_text('{"singles": ')
    assert empties.record("cardkingdom/singles", "empty list", AT).runs == 1
    (aside,) = (data_dir / "cardkingdom").glob("empty-answers.json.damaged-*")
    assert aside.read_text() == '{"singles": ' and "empty-answers.json" in caplog.text


def test_a_list_with_no_stamp_is_set_aside_once_and_fails(data_dir, tracker):
    unstamped = ck(made=None)
    res = run(Store(answers(**{SINGLES.url: unstamped})), tracker)
    aside = data_dir / "cardkingdom" / "aside"
    name = "cardkingdom/aside/singles-2026-09-27T205150Z.json.gz"
    why = f"pricelist: no created_at in it; set aside as {name}, asked again next run"
    assert res.failed == [("Card Kingdom singles", why)] and res.kept == [
        "Card Kingdom sealed"
    ]
    assert (
        gzip.decompress((aside / "singles-2026-09-27T205150Z.json.gz").read_bytes())
        == unstamped
    )
    assert checks()[0] == {
        "at": "2026-09-27T205150Z",
        "list": "singles",
        "result": "failed",
        "why": why,
        "publish": None,
        "served_sha256": hashlib.sha256(unstamped).hexdigest(),
        "served_size": len(unstamped),
        "aside": name,
    }
    run(
        Store(answers(**{SINGLES.url: unstamped})),
        tracker,
        at=AT + timedelta(minutes=5),
    )
    said = (
        "pricelist: no created_at in it; a copy of this publish is set aside already "
        f"as {name}"
    )
    outcome = tracker.outcomes()[
        "Card Kingdom singles"
    ]  # no ETag: the same bytes aren't kept twice
    assert outcome == ("fail", f"{said}, asked again next run")
    run(
        Store(answers(**{SINGLES.url: ck(made="whenever")}))
    )  # a stamp that isn't a time, other bytes: kept
    assert sorted(p.name for p in aside.iterdir()) == [
        "singles-2026-09-27T205150Z-2.json.gz",
        "singles-2026-09-27T205150Z.json.gz",
    ]
    assert run(Store(answers())).kept == ["Card Kingdom singles"]


def test_a_list_that_isnt_whole_is_set_aside_once_a_publish(data_dir, tracker):
    whole = ck()
    res = run(Store(answers(**{SINGLES.url: whole[:-200]})), tracker)
    name = "cardkingdom/aside/singles-2026-09-27T205150Z.json.gz"
    why = "pricelist: not the expected JSON"
    assert res.failed == [
        ("Card Kingdom singles", f"{why}; set aside as {name}, asked again next run")
    ]
    assert gzip.decompress((data_dir / name).read_bytes()) == whole[:-200]
    run(
        Store(answers(**{SINGLES.url: whole[:-300]})),
        tracker,
        at=AT + timedelta(minutes=5),
    )
    said = (
        f"{why}; a copy of this publish is set aside already as {name}, asked again "
        "next run"
    )
    assert tracker.outcomes()["Card Kingdom singles"] == (
        "fail",
        said,
    )  # its stamp names the publish
    assert len(list((data_dir / "cardkingdom" / "aside").iterdir())) == 1
    last = [entry for entry in checks() if entry["list"] == "singles"][-1]
    assert (
        last["not_kept"] is True
        and last["publish"] == "2026-09-27T200838Z"
        and "aside" not in last
    )
    assert run(Store(answers()), at=AT + timedelta(minutes=10)).kept == [
        "Card Kingdom singles"
    ]


def test_a_list_with_no_stamp_is_named_by_its_etag(data_dir, tracker):
    url = pricelists.MANA_POOL[0].url
    unstamped = json.dumps(
        {"meta": {}, "data": [{"scryfall_id": "s1", "price_cents": 180}]}
    ).encode()
    urls = {plist.url: mp() for plist in pricelists.MANA_POOL}
    for minutes, body in ((0, unstamped), (5, unstamped.replace(b"180", b"181"))):
        run(
            Store(urls | {url: body}, {url: '"v1"'}),
            tracker,
            at=AT + timedelta(minutes=minutes),
            lists=pricelists.MANA_POOL,
        )
    assert (
        len(list((data_dir / "manapool" / "aside").iterdir())) == 1
    )  # other bytes, the same ETag
    last = [
        entry
        for entry in checks("manapool")
        if entry["list"] == pricelists.MANA_POOL[0].name
    ][-1]
    assert last["publish"] == '"v1"' and last["not_kept"] is True
    assert (
        watching.load_tags("manapool").get(pricelists.MANA_POOL[0].name) is None
    )  # asked for whole again


def test_a_list_made_more_than_minutes_after_it_was_fetched_is_set_aside_and_not_kept(
    data_dir, tracker
):
    later = ck(made="2026-09-27 21:00:00")
    res = run(Store(answers(**{SINGLES.url: later})), tracker)
    name = "cardkingdom/aside/singles-2026-09-27T205150Z.json.gz"
    why = (
        "pricelist says it was made at 2026-09-28 04:00 UTC, after it was fetched, so "
        f"its clock isn't Pacific time; set aside as {name}, asked again next run"
    )
    assert res.failed == [("Card Kingdom singles", why)] and kept(data_dir) == {}
    assert gzip.decompress((data_dir / name).read_bytes()) == later


def test_a_list_made_in_the_hour_the_clocks_go_back_is_read_as_the_earlier_and_says_so(
    data_dir, tracker
):
    autumn = ck(made="2026-11-01 01:30:00")
    run(
        Store(answers(**{SINGLES.url: autumn})),
        tracker,
        at=datetime(2026, 11, 1, 9, 40, tzinfo=UTC),
    )
    assert list(kept(data_dir)) == ["2026-11-01T083000Z"]
    outcome, said = tracker.outcomes()["Card Kingdom singles"]
    assert outcome == "warn" and said.endswith(
        "its created_at names no zone and falls in an hour the clocks changed: read as "
        "the earlier"
    )


def test_a_list_whose_meta_holds_an_empty_data_array_beside_real_rows_is_kept(data_dir):
    nested = json.dumps(
        {
            "meta": {"created_at": "2026-09-27 13:08:38"},
            "x": {"data": []},
            "data": [{"id": 1}],
        }
    ).encode()
    assert run(Store(answers(**{SINGLES.url: nested}))).kept == [
        "Card Kingdom singles",
        "Card Kingdom sealed",
    ]
    assert runs.rebuild(kept(data_dir)["2026-09-27T200838Z"]) == nested


def test_a_stamp_is_read_only_from_the_meta_the_list_opens_with(data_dir, tracker):
    late = (
        b'{"meta": {"base_url": "x"}, "data": [{"created_at": "2026-09-27 13:08:38"}]}'
    )
    res = run(Store(answers(**{SINGLES.url: late})), tracker)
    assert res.failed[0][1].startswith("pricelist: no created_at in it; set aside as")


def test_a_new_etag_with_a_kept_stamp_has_its_list_read_and_compared_before_it_is_taken(
    data_dir, tracker
):
    url = pricelists.MANA_POOL[0].url
    run(Store({url: mp()}, {url: '"v1"'}), lists=pricelists.MANA_POOL[:1])
    other = mp().replace(b'"price_cents": 180', b'"price_cents": 999')
    store = Store({url: other}, {url: '"v2"'})
    res = run(
        store, tracker, at=AT + timedelta(minutes=5), lists=pricelists.MANA_POOL[:1]
    )
    name = "manapool/aside/singles-2026-09-27T205650Z.json.gz"
    assert (
        res.same == ["Mana Pool singles"]
        and gzip.decompress((data_dir / name).read_bytes()) == other
    )
    assert tracker.outcomes()["Mana Pool singles"] == (
        "warn",
        "have the list made 2026-09-27 20:23 UTC; this copy isn't the one kept: set "
        f"aside as {name}",
    )
    assert checks("manapool")[-1] | {"at": ""} == {
        "at": "",
        "list": "singles",
        "result": "known",
        "made": "2026-09-27T202347.529Z",
        "same": False,
        "aside": name,
    }
    assert watching.load_tags("manapool") == {
        "singles": '"v2"'
    }  # read whole, so its ETag is taken


def test_a_list_known_by_its_first_bytes_gives_no_etag(data_dir):
    url = pricelists.MANA_POOL[0].url
    run(Store({url: mp()}, {url: '"v1"'}), lists=pricelists.MANA_POOL[:1])
    (data_dir / "manapool" / "watch-etags.json").unlink()
    again = Store({url: mp()}, {url: '"v2"'})
    assert run(again, lists=pricelists.MANA_POOL[:1]).same == ["Mana Pool singles"]
    assert watching.load_tags("manapool") == {}  # hung up on: its body never compared


def test_damage_found_in_a_base_is_a_warning_and_mended(data_dir, tracker):
    run(Store(answers()))
    first, copy = runs.copies(kept(data_dir)["2026-09-27T200838Z"].parent)
    copy.write_bytes(b"damaged")
    later = ck(made="2026-09-27 16:08:38", price="0.41")
    run(Store(answers(**{SINGLES.url: later})), tracker, at=AT + timedelta(hours=3))
    outcome, said = tracker.outcomes()["Card Kingdom singles"]
    assert (
        outcome == "warn"
        and "2026-09-27T200838Z.copy.json.zst was damaged: set aside as" in said
    )
    assert copy.read_bytes() == first.read_bytes()


def test_a_list_that_doesn_t_read_back_is_set_aside_and_fails(
    data_dir, tracker, monkeypatch
):
    real = runs.write
    monkeypatch.setattr(runs, "write", lambda path, data: real(path, data[:-4]))
    res = run(Store(answers()), tracker)
    (label, why), _ = res.failed
    assert label == "Card Kingdom singles" and why.endswith(
        "; the list is kept aside as "
        "cardkingdom/aside/singles-2026-09-27T205150Z.json.gz"
    )
    assert (
        gzip.decompress(
            (
                data_dir
                / "cardkingdom"
                / "aside"
                / "singles-2026-09-27T205150Z.json.gz"
            ).read_bytes()
        )
        == ck()
    )


def test_a_run_finding_the_store_s_lock_held_asks_nothing(data_dir, tracker):
    store = Store(answers())
    with locks.held(data_dir / "cardkingdom" / "watch.lock") as mine:
        assert mine
        res = run(store, tracker)
    assert res.busy and store.sent == [] and watching.files("cardkingdom") == []
    assert tracker.outcomes() == {
        "Card Kingdom": ("ok", "another run is asking for its lists")
    }


def test_a_list_wrapped_in_html_is_kept_wrapped(data_dir):
    wrapped = b"<html><head></head><body>" + ck() + b"</body></html>"
    assert "Card Kingdom singles" in run(Store(answers(**{SINGLES.url: wrapped}))).kept
    (path,) = kept(data_dir).values()
    assert runs.rebuild(path) == wrapped  # as returned; the loader unwraps it


@pytest.mark.parametrize(
    "body",
    [
        b"<html><body>Service Unavailable</body></html>",
        b'{"error": "rate limited"}',
        ck()[:-40],  # cut off
        b"[]",
        b"",
    ],
)
def test_a_body_that_isnt_a_whole_list_is_set_aside_and_no_list_kept(
    data_dir, tracker, body
):
    res = run(Store(answers(**{SINGLES.url: body})), tracker)
    name = "cardkingdom/aside/singles-2026-09-27T205150Z.json.gz"
    why = f"pricelist: not the expected JSON; set aside as {name}, asked again next run"
    assert res.failed == [("Card Kingdom singles", why)]
    assert res.kept == ["Card Kingdom sealed"] and kept(data_dir) == {}
    assert gzip.decompress((data_dir / name).read_bytes()) == body
    assert sorted(p.name for p in (data_dir / "cardkingdom" / "lists").iterdir()) == [
        "sealed"
    ]


def test_a_list_ending_in_a_newline_is_kept():
    assert (
        "Card Kingdom singles"
        in run(Store(answers(**{SINGLES.url: ck() + b"\n"}))).kept
    )


def test_a_big_list_is_checked_at_its_ends():
    rows = ck(20_000)
    assert len(rows) > 8192
    assert "Card Kingdom singles" in run(Store(answers(**{SINGLES.url: rows}))).kept


def test_failures_are_asked_again_the_next_run(tracker):
    run(
        Store(answers(**{SINGLES.url: net.FetchError("HTTP 503"), SEALED.url: None})),
        tracker,
    )
    assert tracker.outcomes() == {
        "Card Kingdom singles": ("fail", "HTTP 503"),
        "Card Kingdom sealed": ("fail", "sealed_pricelist: HTTP 404"),
    }
    assert run(Store(answers())).kept == ["Card Kingdom singles", "Card Kingdom sealed"]


def test_no_answer_skips_the_store_s_other_lists(data_dir):
    store = Store(
        answers(**{SINGLES.url: net.NoAnswer("no answer after 3 tries (timed out)")})
    )
    res = run(store)
    assert store.sent == [(SINGLES.url, None)]
    assert res.failed == [
        ("Card Kingdom singles", "no answer after 3 tries (timed out)"),
        ("Card Kingdom sealed", "not asked: Card Kingdom gave no answer"),
    ]
    assert [e["result"] for e in checks()] == ["failed", "failed"]


def test_sizes_under_a_megabyte_are_in_kilobytes():
    assert watching.size(49_983) == "50 KB" and watching.size(51_698_006) == "51.7 MB"
    assert watching.size(312) == "312 bytes"


def test_every_store_list_has_its_own_folder():
    lists = [*pricelists.CARD_KINGDOM, *pricelists.MANA_POOL]
    assert (
        len({(p.store, p.name) for p in lists})
        == len({p.label for p in lists})
        == len(lists)
        == 5
    )


# ---- the lists kept a day, before
# 2026-09-29 ---------------------------------------------------


def test_a_list_kept_a_day_holds_when_it_was_made_and_fetched(tmp_path):
    path = tmp_path / "2026-09-27" / "singles.json.gz"
    path.parent.mkdir()
    path.write_bytes(gzip.compress(ck(), mtime=1_790_000_000))
    assert pricelists.kept_made(path, SINGLES) == datetime(
        2026, 9, 27, 20, 8, 38, tzinfo=UTC
    )
    assert pricelists.fetched(path) == datetime.fromtimestamp(1_790_000_000, UTC)
    (tmp_path / "broken.json.gz").write_bytes(b"not gzip")
    assert pricelists.kept_made(tmp_path / "broken.json.gz", SINGLES) is None


def test_a_file_with_no_gzip_time_has_no_fetch_time(tmp_path):
    (tmp_path / "zero.gz").write_bytes(gzip.compress(b"{}", mtime=0))
    (tmp_path / "plain.json").write_bytes(b"{}")
    assert pricelists.fetched(tmp_path / "zero.gz") is None
    assert pricelists.fetched(tmp_path / "plain.json") is None


# ---- riffle watch
# <store> ----------------------------------------------------------------------


def test_riffle_watch_keeps_a_store_s_lists(monkeypatch):
    calls = []
    monkeypatch.setattr(
        pricelists,
        "watch",
        lambda lists, tracker: calls.append(lists) or pricelists.Watch(),
    )
    assert invoke("watch", "manapool").exit_code == 0 and calls == [
        pricelists.MANA_POOL
    ]


def test_riffle_watch_exits_1_when_a_list_fails(monkeypatch):
    def failing(lists, tracker):
        tracker.step("Mana Pool singles").fail("HTTP 503")
        return pricelists.Watch()

    monkeypatch.setattr(pricelists, "watch", failing)
    result = invoke("watch", "manapool")
    assert result.exit_code == 1 and "1 step failed: Mana Pool singles" in result.output


def test_riffle_watch_names_the_stores_when_given_another(plain):
    result = invoke("watch", "tcgplayer")
    said = (
        "'tcgplayer' has no lists to watch; the stores: cardkingdom, manapool, "
        "cardmarket, tcgcsv"
    )
    assert result.exit_code == 2 and said in plain(result.output)


def test_riffle_watch_runs_tcgcsv_s_and_cardmarket_s_watches(monkeypatch):
    from riffle.ingest.remote import cardmarket, tcgcsv

    calls = []
    monkeypatch.setattr(tcgcsv, "watch", lambda tracker: calls.append("tcgcsv"))
    monkeypatch.setattr(cardmarket, "watch", lambda tracker: calls.append("cardmarket"))
    assert (
        invoke("watch", "tcgcsv").exit_code == 0
        and invoke("watch", "cardmarket").exit_code == 0
    )
    assert calls == ["tcgcsv", "cardmarket"]


def test_the_stores_tab_complete():
    assert _complete_store("man") == ["manapool"]
    assert _complete_store("c") == ["cardkingdom", "cardmarket"]


def test_a_check_is_logged_to_the_second(data_dir):
    run(Store(answers()), at=AT.replace(microsecond=926577))
    assert {e["at"] for e in checks()} == {"2026-09-27T205150Z"}


def test_a_list_already_kept_under_a_new_etag_keeps_the_new_etag():
    url = pricelists.MANA_POOL[0].url
    run(Store({url: mp()}, {url: '"1"'}), lists=pricelists.MANA_POOL[:1])
    moved = Store(
        {url: mp()}, {url: '"2"'}
    )  # the same list, served again under a new ETag
    assert run(moved, lists=pricelists.MANA_POOL[:1]).same == ["Mana Pool singles"]
    again = Store({url: mp()}, {url: '"2"'})
    run(again, lists=pricelists.MANA_POOL[:1])
    assert moved.sent == [(url, '"1"')] and again.sent == [(url, '"2"')]


def tree(folder: Path) -> dict[str, bytes]:
    return {
        path.relative_to(folder).as_posix(): path.read_bytes()
        for path in sorted(folder.rglob("*"))
        if path.is_file()
    }


def watched(
    monkeypatch, kept: Path | None
) -> list[tuple[str, str, list[tuple[str, str]]]]:
    """Run Card Kingdom's watch twice through the real net.fetch_new.

    Return every request sent.

    The store serves singles gzipped under an ETag and sealed plain.
    """
    packed = gzip.compress(ck(), mtime=0)

    def store(req) -> Served:
        if req.get_header("If-none-match") == '"singles-1"':
            return Served(304, "Not Modified", [("ETag", '"singles-1"')])
        if req.full_url == SEALED.url:
            return Served(200, "OK", [("Content-Length", str(len(ck(5))))], ck(5))
        said = [
            ("Content-Encoding", "gzip"),
            ("Content-Length", str(len(packed))),
            ("ETag", '"singles-1"'),
        ]
        return Served(200, "OK", said, packed)

    # No check takes any time, so the log's seconds are the same each run.
    monkeypatch.setattr(time, "monotonic", lambda: 0.0)
    requests = serve(monkeypatch, store)
    with exchanges.recording(kept, "cardkingdom"):
        for at in (AT, AT + timedelta(minutes=10)):
            res = pricelists.watch(pricelists.CARD_KINGDOM, clock=lambda at=at: at)
            assert not res.failed
    return [(req.get_method(), req.full_url, req.header_items()) for req in requests]


def test_keeping_its_exchanges_changes_nothing_the_watch_asks_or_keeps(
    data_dir, monkeypatch, tmp_path
):
    asked = watched(monkeypatch, None)
    data_dir.rename(tmp_path / "unrecorded")
    assert watched(monkeypatch, tmp_path / "kept") == asked
    files = tree(data_dir)
    assert files == tree(tmp_path / "unrecorded")
    # Each list kept twice, the log of the four checks, and the ETag for the next run.
    assert len([name for name in files if "/lists/" in name]) == 4
    assert {"cardkingdom/watch/2026-09.jsonl", "cardkingdom/watch-etags.json"} < set(
        files
    )
    sent = [
        ("User-agent", net.USER_AGENT),
        ("Accept", "application/json"),
        ("Accept-encoding", "gzip"),
    ]
    assert asked == [
        ("GET", SINGLES.url, sent),
        ("GET", SEALED.url, sent),
        ("GET", SINGLES.url, [*sent, ("If-none-match", '"singles-1"')]),
        ("GET", SEALED.url, sent),
    ]
    assert [
        (e.status, e.whole) for e in exchanges.read(tmp_path / "kept" / "cardkingdom")
    ] == [
        (200, True),
        (200, True),
        (304, True),
        (200, True),
    ]
