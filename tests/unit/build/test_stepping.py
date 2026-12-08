"""Making a build again under another engine.

It covers the requirements it is made from, and what is compared.
"""

import json
import subprocess

import pytest

from riffle import build
from riffle.build import manifests, stepping
from riffle.common import files
from riffle.common.errors import Unreadable

LOCKED = "\n".join(
    [
        "click==8.5.1",
        "duckdb==2.0.1",
        "backports-zstd==1.7.0 ; python_full_version < '3.14'",
        "PyArrow==26.0.1",
        "    # via riffle",
    ]
)
BUILD = "20261202T120000Z-abcdef0"
ENGINE = {"python": "3.14.6", "duckdb": "2.0.1", "pyarrow": "26.0.1"}


@pytest.mark.parametrize(
    ("typed", "read"),
    [
        ("duckdb==2.0.0", ("duckdb", "2.0.0")),
        (" PyArrow==26.0.0 ", ("pyarrow", "26.0.0")),
    ],
)
def test_a_step_is_typed_as_a_library_at_one_version(typed, read):
    assert stepping.requirement(typed) == read


@pytest.mark.parametrize(
    "typed", ["duckdb", "duckdb>=2", "duckdb==2.0.0 ; python_version < '4'", "==2", ""]
)
def test_anything_else_is_refused(typed):
    with pytest.raises(
        build.Failed, match=r"is not a library at one version, such as duckdb==2\.0\.0"
    ):
        stepping.requirement(typed)


def test_the_stepped_requirements_are_the_locked_ones_with_named_libraries_changed():
    found = stepping.pinned(
        LOCKED, {"duckdb": "2.0.0", "pyarrow": "26.0.0", "backports-zstd": "1.6.0"}
    )

    assert found.splitlines() == [
        "click==8.5.1",
        "duckdb==2.0.0",
        "backports-zstd==1.6.0 ; python_full_version < '3.14'",
        "PyArrow==26.0.0",
        "    # via riffle",
    ]


def test_a_library_the_build_does_not_require_cannot_be_stepped():
    with pytest.raises(build.Failed) as refused:
        stepping.pinned(LOCKED, {"numpy": "3.0", "duckdb": "2.0.0"})

    assert (
        str(refused.value)
        == "the build does not require numpy, so there is nothing to step"
    )


class Commands:
    """Stands in for uv and the second environment.

    It records each command and answers as told.
    """

    def __init__(self, verified: dict, code: int = 0) -> None:
        self.ran: list[list[str]] = []
        self.verified = verified
        self.code = code
        self.linked: dict[str, str] = {}

    def __call__(self, words, **_more):
        self.ran.append([str(word) for word in words])
        if list(words[:2]) == ["uv", "export"]:
            return subprocess.CompletedProcess(words, 0, LOCKED, "")
        if list(words[:2]) == ["uv", "venv"]:
            (files.Path(words[-1]) / "bin").mkdir(parents=True)
        if str(words[0]).endswith("riffle"):
            root = files.Path(words[-1])
            self.linked = {
                path.name: str(path.resolve())
                for path in root.iterdir()
                if path.is_symlink()
            }
            self.manifest = manifests.read(root / "builds" / BUILD / manifests.NAME)
            return subprocess.CompletedProcess(
                words, self.code, json.dumps(self.verified), ""
            )
        return subprocess.CompletedProcess(words, 0, "", "")


@pytest.fixture
def kept(tmp_path):
    """A data directory with a store and one kept build's manifest."""
    root = tmp_path / "data"
    (root / "captures" / "warc").mkdir(parents=True)
    files.write_json(
        root / "builds" / BUILD / manifests.NAME,
        {"schema_version": manifests.VERSION, "build_id": BUILD, "engine": ENGINE},
    )
    return root


def test_a_step_verifies_the_build_in_an_environment_of_the_stepped_requirements(
    kept, tmp_path, monkeypatch
):
    again = ENGINE | {"pyarrow": "26.0.0"}
    commands = Commands(
        {"build": BUILD, "engine": again, "bytes": ["catalog.items"], "content": []}
    )
    monkeypatch.setattr(subprocess, "run", commands)
    venv = tmp_path / "venv"

    found = stepping.step(BUILD, {"pyarrow": "26.0.0"}, venv, root=kept)

    assert found == stepping.Stepped(BUILD, ENGINE, again, ("catalog.items",), ())
    assert found.ok
    assert "PyArrow==26.0.0" in (venv / "requirements.txt").read_text(encoding="utf-8")
    assert [words[:3] for words in commands.ran[:4]] == [
        ["uv", "export", "--frozen"],
        ["uv", "venv", "--python"],
        ["uv", "pip", "install"],
        ["uv", "pip", "install"],
    ]
    assert commands.ran[2][-2:] == ["-r", str(venv.resolve() / "requirements.txt")]
    assert commands.ran[3][-3:] == ["--no-deps", "-e", str(stepping.CHECKOUT)]
    assert commands.ran[4][:5] == [
        str(venv.resolve() / "bin" / "riffle"),
        "build",
        "verify",
        BUILD,
        "--json",
    ]


def test_the_second_environment_reads_the_store_through_links_and_parses_it_itself(
    kept, tmp_path, monkeypatch
):
    (kept / "parsed").mkdir()
    commands = Commands({"build": BUILD, "engine": ENGINE, "bytes": [], "content": []})
    monkeypatch.setattr(subprocess, "run", commands)

    stepping.step(BUILD, {"duckdb": "2.0.0"}, tmp_path / "venv", root=kept)

    assert commands.linked == {"captures": str((kept / "captures").resolve())}
    assert commands.manifest["build_id"] == BUILD


def test_rows_that_differ_under_the_other_engine_are_not_ok(
    kept, tmp_path, monkeypatch
):
    said = {
        "build": BUILD,
        "engine": ENGINE,
        "bytes": ["catalog.items"],
        "content": ["catalog.items"],
    }
    monkeypatch.setattr(subprocess, "run", Commands(said, code=stepping.FOUND))

    found = stepping.step(BUILD, {"duckdb": "2.0.0"}, tmp_path / "venv", root=kept)

    assert not found.ok
    assert found.content == ("catalog.items",)


def test_a_command_that_fails_says_what_it_was_doing_and_what_it_said(
    kept, tmp_path, monkeypatch
):
    def refuse(words, **_more):
        if list(words[:2]) == ["uv", "export"]:
            return subprocess.CompletedProcess(words, 0, LOCKED, "")
        return subprocess.CompletedProcess(words, 1, "", "no version of duckdb fits\n")

    monkeypatch.setattr(subprocess, "run", refuse)

    with pytest.raises(build.Failed) as failed:
        stepping.step(BUILD, {"duckdb": "9.9.9"}, tmp_path / "venv", root=kept)

    assert (
        str(failed.value)
        == "could not make the second environment: no version of duckdb fits"
    )


def test_a_machine_without_uv_says_so(kept, tmp_path, monkeypatch):
    def missing(words, **_more):
        raise FileNotFoundError("uv")

    monkeypatch.setattr(subprocess, "run", missing)

    with pytest.raises(build.Failed, match="could not read the locked requirements"):
        stepping.step(BUILD, {"duckdb": "2.0.0"}, tmp_path / "venv", root=kept)


def test_the_second_environment_is_never_made_inside_the_checkout(kept):
    with pytest.raises(build.Failed, match="is inside the checkout"):
        stepping.step(
            BUILD, {"duckdb": "2.0.0"}, stepping.CHECKOUT / "scratch-venv", root=kept
        )


def test_a_build_that_is_not_kept_cannot_be_stepped(kept, tmp_path):
    with pytest.raises(Unreadable):
        stepping.step(
            "20200101T000000Z-none", {"duckdb": "2.0.0"}, tmp_path / "venv", root=kept
        )
