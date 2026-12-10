"""The private picture cache, filled from a made-up picture server."""

from datetime import timedelta

import httpx
import pytest

from riffle import pictures
from riffle.common import files, times
from riffle.pictures import Wanted
from riffle.sources.http import Client
from riffle.sources.pace import Limits
from riffle.sources.pictures import Served
from tests.providers.support import NOW, Site
from tests.unit.captures.support import Clock

HOST = "images.example"
PNG = b"\x89PNG\r\n\x1a\n" + b"\x00" * 24
JPEG = b"\xff\xd8\xff\xe0" + b"\x00" * 24
SERVED = Served(
    "example",
    (HOST,),
    Limits(requests=2, window=timedelta(seconds=60), gap=timedelta(seconds=1)),
    1 << 20,
)


def want(name: str, game: str = "fab") -> Wanted:
    return Wanted(
        game, f"{name:0>8}-0000-5000-8000-000000000000", f"https://{HOST}/{name}.png"
    )


def run(site: Site, wanted, root, clock: Clock | None = None, served: Served = SERVED):
    held = clock or Clock(NOW)
    return pictures.fetch(
        wanted,
        [served],
        root=root,
        clock=held,
        sleep=held.sleep,
        client=lambda each: Client(
            each.hosts, transport=httpx.MockTransport(site), clock=held
        ),
    )


def test_one_picture_per_piece_of_art_is_wanted_not_foil_if_possible_and_first_by_id():
    rows = [
        {
            "game_id": "fab",
            "product_id": "b",
            "illustration_id": "art",
            "finishes": ["nonfoil"],
            "image_url": "u/b",
        },
        {
            "game_id": "fab",
            "product_id": "a",
            "illustration_id": "art",
            "finishes": ["cold_foil"],
            "image_url": "u/a",
        },
        {
            "game_id": "fab",
            "product_id": "c",
            "illustration_id": "art",
            "finishes": ["nonfoil"],
            "image_url": "u/c",
        },
        {
            "game_id": "fab",
            "product_id": "d",
            "illustration_id": "other",
            "finishes": [],
            "image_url": "u/d",
        },
        {
            "game_id": "fab",
            "product_id": "e",
            "illustration_id": None,
            "finishes": [],
            "image_url": "u/e",
        },
        {
            "game_id": "fab",
            "product_id": "f",
            "illustration_id": "bare",
            "finishes": [],
            "image_url": None,
        },
    ]

    chosen = pictures.wanted(rows)

    assert chosen == [Wanted("fab", "art", "u/b"), Wanted("fab", "other", "u/d")]
    assert pictures.wanted(reversed(rows)) == chosen


def test_a_picture_is_kept_under_its_game_by_its_art_and_never_in_the_capture_store(
    tmp_path,
):
    one = want("1")

    done = run(Site({one.url: PNG}), [one], tmp_path)

    assert done.kept == [one]
    kept = pictures.path(one.illustration_id, "fab", root=tmp_path)
    assert (
        kept
        == tmp_path / "pictures" / "fab" / one.illustration_id[:2] / one.illustration_id
    )
    assert kept.read_bytes() == PNG
    assert not (tmp_path / "captures").exists()


def test_a_second_run_asks_only_for_the_pictures_the_first_did_not_keep(tmp_path):
    one, two = want("1"), want("2")
    site = Site({one.url: PNG, two.url: (503, b"busy", {"Retry-After": "600"})})
    clock = Clock(NOW)

    first = run(site, [one, two], tmp_path, clock)
    site.pages[two.url] = JPEG
    paused = run(site, [one, two], tmp_path, clock)
    clock.now += timedelta(minutes=11)
    later = run(site, [one, two], tmp_path, clock)

    assert first.kept == [one]
    until = times.stamp(NOW + timedelta(seconds=601))
    assert (
        first.stopped == paused.stopped == {"example": f"asked to wait until {until}"}
    )
    assert paused.kept == []
    assert later.kept == [two]
    assert later.already == 1
    assert site.urls == [one.url, two.url, two.url]


def test_pictures_are_asked_at_the_pace_the_source_states(tmp_path):
    wanted = [want(str(n)) for n in range(3)]
    clock = Clock(NOW)

    done = run(Site({each.url: PNG for each in wanted}), wanted, tmp_path, clock)

    assert len(done.kept) == 3
    assert clock.waits == [1.0, 59.0]


def test_an_answer_that_is_not_a_picture_is_not_kept_and_a_missing_one_is_said_missing(
    tmp_path,
):
    page, gone = want("1"), want("2")

    done = run(Site({page.url: b"<html>sign in</html>"}), [page, gone], tmp_path)

    assert done.failed == {page.url: "the answer is not a picture"}
    assert done.missing == [gone]
    assert not pictures.path(page.illustration_id, "fab", root=tmp_path).exists()


def test_a_held_source_and_a_host_no_source_serves_are_never_asked(tmp_path):
    one, stray = (
        want("1"),
        Wanted("fab", "stray", "https://elsewhere.example/stray.png"),
    )
    site = Site({one.url: PNG})
    held = Served(
        SERVED.source,
        SERVED.hosts,
        SERVED.limits,
        SERVED.max_bytes,
        "its terms are unread",
    )

    done = run(site, [one, stray], tmp_path, served=held)

    assert done.stopped == {"example": "held: its terms are unread"}
    assert done.failed == {stray.url: "no source serves pictures from its host"}
    assert site.urls == []


def test_a_folder_with_a_picture_or_a_link_into_the_cache_is_refused(tmp_path):
    one = want("1")
    run(Site({one.url: PNG}), [one], tmp_path)
    release = tmp_path / "release"
    (release / "catalog").mkdir(parents=True)
    (release / "catalog" / "items.parquet").write_bytes(b"PAR1")

    pictures.refuse(release, root=tmp_path)
    (release / "art").symlink_to(
        pictures.path(one.illustration_id, "fab", root=tmp_path)
    )
    with pytest.raises(pictures.Leaked, match="holds 1 pictures"):
        pictures.refuse(release, root=tmp_path)
    (release / "art").unlink()
    (release / "cover.jpg").write_bytes(JPEG)
    with pytest.raises(pictures.Leaked, match=r"cover\.jpg"):
        pictures.refuse(release, root=tmp_path)


def test_the_table_contracts_hold_no_picture():
    assert pictures.leaked(files.CONTRACTS) == []
