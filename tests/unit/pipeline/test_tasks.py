"""The orchestrator's tasks as plain functions, each leaving one line in the job log."""

import json
from types import SimpleNamespace

import pytest
import riffle_core
import typer

from riffle import build, curation
from riffle import pictures as picture_cache
from riffle.build import NoInput, recognition
from riffle.cli import app
from riffle.common import files
from riffle.jobs import log
from riffle.jobs.tools import Done
from riffle.pipeline import tasks
from riffle.pipeline.tasks import Failed
from tests.unit.jobs.support import logged


def made(held=()):
    return SimpleNamespace(id="20261202T040000Z-abc", tables=(1, 2, 3), held=held)


class Rsync:
    """Stands in for rsync: keeps each command and where it ran, and answers as told."""

    def __init__(self, answer=None):
        self.answer = answer or Done(0)
        self.calls = []

    def __call__(self, command, cwd=None, env=None):
        self.calls.append((list(command), cwd))
        return self.answer


def test_parsing_parses_the_captures_and_records_the_run(tmp_path, monkeypatch):
    monkeypatch.setattr(build, "parse", lambda root: [object(), object()])

    said = tasks.run("parse", root=tmp_path)

    assert said == "2 captures parsed"
    assert logged(tmp_path) == [("parse", log.OK, "2 captures parsed")]


def test_parsing_with_no_captures_is_recorded_as_skipped_and_is_no_failure(
    tmp_path, monkeypatch
):
    def nothing(root):
        raise NoInput("the store holds no capture")

    monkeypatch.setattr(build, "parse", nothing)

    tasks.run("parse", root=tmp_path)

    assert logged(tmp_path) == [("parse", log.SKIPPED, "the store holds no capture")]


def test_the_build_builds_the_public_datasets_and_then_the_private_one_alone(
    tmp_path, monkeypatch
):
    asked = []

    def building(datasets=None, *, root=None):
        asked.append(datasets)
        return made(("market",) if datasets is None else ())

    monkeypatch.setattr(build, "build", building)

    tasks.run("build", root=tmp_path)
    tasks.run("build-private", root=tmp_path)

    assert asked == [None, ["private"]]
    assert logged(tmp_path) == [
        ("build", log.OK, "build 20261202T040000Z-abc: 3 tables, market held"),
        ("build-private", log.OK, "build 20261202T040000Z-abc: 3 tables"),
    ]


def test_a_build_that_fails_is_recorded_as_failed_and_the_error_goes_on(
    tmp_path, monkeypatch
):
    def broken(datasets=None, *, root=None):
        raise build.Failed("a model did not build")

    monkeypatch.setattr(build, "build", broken)

    with pytest.raises(build.Failed):
        tasks.run("build", root=tmp_path)

    assert logged(tmp_path) == [("build", log.FAILED, "a model did not build")]


def verified(ok=True):
    return SimpleNamespace(
        build="b2", ok=ok, content=() if ok else ("catalog.items",), bytes=()
    )


def test_verification_makes_the_newest_build_again(tmp_path, monkeypatch):
    asked = []
    monkeypatch.setattr(build, "builds", lambda root: ["b1", "b2"])
    monkeypatch.setattr(
        build, "verify", lambda which, root: asked.append(which) or verified()
    )

    tasks.run("verify-build", root=tmp_path)

    assert asked == ["b2"]
    assert logged(tmp_path) == [
        ("verify-build", log.OK, "build b2 made again is the build kept")
    ]


def test_a_build_made_again_that_differs_is_recorded_as_failed(tmp_path, monkeypatch):
    monkeypatch.setattr(build, "builds", lambda root: ["b2"])
    monkeypatch.setattr(build, "verify", lambda which, root: verified(ok=False))

    with pytest.raises(Failed, match=r"catalog\.items"):
        tasks.run("verify-build", root=tmp_path)

    assert logged(tmp_path) == [
        ("verify-build", log.FAILED, "build b2 made again differs in catalog.items")
    ]


def test_verification_with_no_build_kept_is_skipped(tmp_path, monkeypatch):
    monkeypatch.setattr(build, "builds", lambda root: [])

    tasks.run("verify-build", root=tmp_path)

    assert logged(tmp_path)[0][:2] == ("verify-build", log.SKIPPED)


def test_the_sync_copies_each_public_dataset_and_never_the_private_one(
    tmp_path, monkeypatch
):
    served = {"catalog": "b2", "market": "b1", "private": "b3"}
    monkeypatch.setattr(build, "served", lambda root: served)
    rsync = Rsync()

    said = tasks.run("sync", "mac:riffle/builds", root=tmp_path, runner=rsync)

    ((command, cwd),) = rsync.calls
    assert command == [
        "rsync",
        "--archive",
        "--delete",
        "--relative",
        "b2/catalog/",
        "b1/market/",
        "mac:riffle/builds",
    ]
    assert cwd == files.layout(tmp_path).builds
    assert said == "copied catalog, market to mac:riffle/builds"


def test_the_sync_with_no_mac_named_or_nothing_current_is_skipped(
    tmp_path, monkeypatch
):
    monkeypatch.setattr(build, "served", lambda root: {"private": "b3"})

    tasks.run("sync", "", root=tmp_path, runner=Rsync())
    tasks.run("sync", "mac:builds", root=tmp_path, runner=Rsync())

    assert [line[1] for line in logged(tmp_path)] == [log.SKIPPED, log.SKIPPED]


def test_a_sync_rsync_refuses_is_recorded_as_failed(tmp_path, monkeypatch):
    monkeypatch.setattr(build, "served", lambda root: {"catalog": "b2"})

    with pytest.raises(Failed, match="no route to host"):
        tasks.run(
            "sync",
            "mac:builds",
            root=tmp_path,
            runner=Rsync(Done(12, err="no route to host")),
        )

    assert logged(tmp_path)[0][:2] == ("sync", log.FAILED)


PRINTINGS = [
    {
        "game_id": "fab",
        "product_id": "p2",
        "illustration_id": "art1",
        "image_url": "https://img.example/2",
    },
    {
        "game_id": "fab",
        "product_id": "p1",
        "illustration_id": "art1",
        "image_url": "https://img.example/1",
    },
    {
        "game_id": "fab",
        "product_id": "p3",
        "illustration_id": "art2",
        "image_url": "https://img.example/3",
    },
]


def source(name, **options):
    pace = {"requests": 1, "window_seconds": 1}
    return {
        "name": name,
        "store": "captures",
        "hosts": [f"{name}.example"],
        "pace": pace,
        "options": options,
    }


def current_catalog(monkeypatch, build_id="b2"):
    monkeypatch.setattr(
        build,
        "current",
        lambda dataset, root: build_id if dataset == "catalog" else None,
    )


def test_the_picture_fetch_asks_each_picture_source_for_one_of_each_piece_of_art(
    tmp_path, monkeypatch
):
    current_catalog(monkeypatch)
    read = []
    monkeypatch.setattr(
        build,
        "rows",
        lambda which, dataset, table, root: (
            read.append((which, dataset, table)) or PRINTINGS
        ),
    )
    served = {
        "hosts": ["img.example"],
        "requests": 1,
        "window_seconds": 2,
        "max_bytes": 1024,
    }
    sources = {
        "plain": source("plain"),
        "pictured": source("pictured", pictures=served),
    }
    monkeypatch.setattr(curation, "sources", lambda: sources)
    asked = []

    def fetching(wanted, sources, *, root):
        asked.append((wanted, sources, root))
        return picture_cache.Fetched(
            kept=wanted[:1], already=1, stopped={"pictured": "asked to wait"}
        )

    monkeypatch.setattr(picture_cache, "fetch", fetching)

    said = tasks.run("pictures", root=tmp_path)

    ((wanted, given, root),) = asked
    assert read == [("b2", "catalog", "printings")]
    assert [(each.illustration_id, each.url) for each in wanted] == [
        ("art1", "https://img.example/1"),
        ("art2", "https://img.example/3"),
    ]
    assert [(each.source, each.hosts, each.max_bytes) for each in given] == [
        ("pictured", ("img.example",), 1024)
    ]
    assert root == tmp_path
    assert (
        said
        == "1 pictures kept, 1 already held, 0 missing, 0 failed; pictured asked to "
        "wait"
    )
    assert logged(tmp_path) == [("pictures", log.OK, said)]


def test_the_picture_fetch_with_no_catalog_or_no_source_of_pictures_is_skipped(
    tmp_path, monkeypatch
):
    monkeypatch.setattr(build, "current", lambda dataset, root: None)
    tasks.run("pictures", root=tmp_path)
    current_catalog(monkeypatch)
    monkeypatch.setattr(build, "rows", lambda *args, root: PRINTINGS)
    monkeypatch.setattr(curation, "sources", lambda: {"plain": source("plain")})
    tasks.run("pictures", root=tmp_path)

    assert [line[1:] for line in logged(tmp_path)] == [
        (log.SKIPPED, "no catalog is current, so there are no printings to read"),
        (log.SKIPPED, "no source's definition says it serves pictures"),
    ]


def test_each_game_with_numbers_gets_a_recognition_index_kept_with_its_printings(
    tmp_path, monkeypatch
):
    current_catalog(monkeypatch)
    asked = []
    island = riffle_core.Printing(
        game="fab",
        card_id=None,
        name="Island",
        set_code="TST",
        edition=None,
        collector_number="1",
        art_variation=None,
        pitch=None,
        language="en",
    )
    printings = (riffle_core.ProductPrinting("p1", "i1", island),)

    def indexing(build_id, game, *, root):
        asked.append((build_id, game, root))
        return recognition.Index(game, "exact-bytes-1", b"index", 4, ("p9",), printings)

    monkeypatch.setattr(recognition, "recognised", lambda: {"fab": {}})
    monkeypatch.setattr(recognition, "index", indexing)

    said = tasks.run("recognition-index", root=tmp_path)

    held = recognition.folder("b2", "fab", root=tmp_path)
    assert asked == [("b2", "fab", tmp_path)]
    assert (held / "recognition.index").read_bytes() == b"index"
    assert json.loads((held / "printings.json").read_text(encoding="utf-8")) == {
        "p1": {
            "item_id": "i1",
            "name": "Island",
            "set_code": "TST",
            "collector_number": "1",
            "language": "en",
        }
    }
    assert said == "build b2: fab 4 entries, 1 printings unpictured"


def test_the_recognition_index_with_no_game_to_make_one_for_is_skipped(
    tmp_path, monkeypatch
):
    current_catalog(monkeypatch)
    monkeypatch.setattr(recognition, "recognised", dict)

    tasks.run("recognition-index", root=tmp_path)

    assert logged(tmp_path)[0][:2] == ("recognition-index", log.SKIPPED)


def test_every_task_has_a_function_and_each_hand_run_command_is_on_the_command_line():
    commands = typer.main.get_command(app)

    for task in tasks.TASKS.values():
        assert callable(task.function), task.name
        if task.command:
            group = commands.commands[task.command[1]]  # type: ignore[attr-defined]
            assert task.command[2] in group.commands, (
                f"{task.name}: riffle {' '.join(task.command[1:3])}"
            )
