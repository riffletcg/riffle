import json
import platform
from dataclasses import replace
from datetime import UTC, datetime

import pytest

from riffle.analysis.run_record import (
    RECORD,
    Input,
    Run,
    Software,
    digests,
    pin,
    record,
    run_id,
    this_platform,
    verify,
    write,
)
from riffle.common import hashing
from riffle.common.errors import RiffleError, Unreadable

RUN = Run(
    name="riffle analysis similarity",
    description="How alike each pair of lists is.",
    license="https://spdx.org/licenses/CC-BY-4.0",
    software=Software(
        "riffle",
        "1.2.0",
        commit="0a1b2c3",
        doi="10.5555/riffle",
        url="https://example.org/riffle",
    ),
    started=datetime(2026, 5, 1, 12, 0, 0, tzinfo=UTC),
    ended=datetime(2026, 5, 1, 12, 0, 9, tzinfo=UTC),
    platform="CPython 3.14.0, Linux",
    inputs=(
        Input("metagame", "aa" * 32, version="0.20260430.0", doi="10.5555/metagame"),
        Input("embedding", "bb" * 32, version="3", kind="File"),
    ),
    parameters={"format": "modern", "least games": 20},
    seed=7,
    generator="mt19937/sha256-stream/1",
)


def outputs(folder):
    """Write a run's two outputs into a folder, and return the folder."""
    (folder / "charts").mkdir(parents=True)
    (folder / "pairs.csv").write_text("a,b,similarity\n", encoding="utf-8")
    (folder / "charts" / "top pairs.svg").write_text("<svg/>", encoding="utf-8")
    return folder


def entities(made):
    return {entity["@id"]: entity for entity in made["@graph"]}


def reversed_keys(value):
    """Return a JSON value with every object's keys in the opposite order."""
    if isinstance(value, dict):
        return {key: reversed_keys(value[key]) for key in reversed(value)}
    return [reversed_keys(item) for item in value] if isinstance(value, list) else value


def test_a_record_is_a_process_run_crate_of_one_action_naming_what_ran_read_and_wrote():
    by_id = entities(
        record(RUN, {"pairs.csv": "cc" * 32, "charts/top pairs.svg": "dd" * 32})
    )
    action = by_id["#run"]
    assert by_id[RECORD]["about"] == {"@id": "./"}
    assert by_id[RECORD]["conformsTo"] == {"@id": "https://w3id.org/ro/crate/1.3"}
    assert by_id["./"]["conformsTo"] == {"@id": "https://w3id.org/ro/wfrun/process/0.6"}
    assert by_id["https://w3id.org/ro/wfrun/process/0.6"]["version"] == "0.6"
    assert (by_id["./"]["datePublished"], by_id["./"]["license"]) == (
        "2026-05-01",
        RUN.license,
    )
    assert (
        by_id["./"]["mentions"] == {"@id": "#run"}
        and by_id["./"]["hasPart"] == action["result"]
    )
    assert action["@type"] == "CreateAction" and action["instrument"] == {
        "@id": "#software"
    }
    assert by_id["#software"] == {
        "@id": "#software",
        "@type": "SoftwareApplication",
        "name": "riffle",
        "version": "1.2.0",
        "url": "https://example.org/riffle",
        "identifier": ["https://doi.org/10.5555/riffle", {"@id": "#commit"}],
    }
    assert by_id["#commit"]["value"] == "0a1b2c3"
    assert [
        by_id[ref["@id"]].get("value", by_id[ref["@id"]].get("sha256"))
        for ref in action["object"]
    ] == [
        "bb" * 32,
        "aa" * 32,
        "modern",
        20,
        7,
        "mt19937/sha256-stream/1",
    ]
    assert by_id["https://doi.org/10.5555/metagame"] == {
        "@id": "https://doi.org/10.5555/metagame",
        "@type": "Dataset",
        "name": "metagame",
        "version": "0.20260430.0",
        "sha256": "aa" * 32,
    }
    assert action["result"] == [{"@id": "charts/top%20pairs.svg"}, {"@id": "pairs.csv"}]
    assert by_id["pairs.csv"] == {
        "@id": "pairs.csv",
        "@type": "File",
        "sha256": "cc" * 32,
    }
    assert (action["startTime"], action["endTime"]) == (
        "2026-05-01T12:00:00Z",
        "2026-05-01T12:00:09Z",
    )
    assert action["actionStatus"] == {"@id": "http://schema.org/CompletedActionStatus"}
    assert [by_id[ref["@id"]]["value"] for ref in action["environment"]] == [
        "CPython 3.14.0, Linux",
        1,
    ]
    assert (
        "agent" not in action
        and "error" not in action
        and "containerImage" not in action
    )


def test_a_record_names_no_one_but_the_orcid_it_is_given():
    assert not [
        entity for entity in record(RUN, {})["@graph"] if entity["@type"] == "Person"
    ]
    by_id = entities(record(replace(RUN, orcid="0000-0002-1825-0097"), {}))
    assert by_id["#run"]["agent"] == {"@id": "https://orcid.org/0000-0002-1825-0097"}
    assert by_id["https://orcid.org/0000-0002-1825-0097"]["@type"] == "Person"


def test_a_failed_run_records_its_error_and_a_run_in_a_container_its_image():
    by_id = entities(
        record(
            replace(RUN, error="the release has no matchups table", image="ee" * 32), {}
        )
    )
    assert by_id["#run"]["actionStatus"] == {
        "@id": "http://schema.org/FailedActionStatus"
    }
    assert by_id["#run"]["error"] == "the release has no matchups table"
    assert by_id[by_id["#run"]["containerImage"]["@id"]]["sha256"] == "ee" * 32


def test_a_run_with_nothing_optional_records_only_what_it_has():
    bare = Run(
        name="riffle analysis legality",
        description="Which lists are legal.",
        license="Not released.",
        software=Software("riffle", "1.2.0"),
        started=RUN.started,
        ended=RUN.ended,
        platform=this_platform(),
    )
    by_id = entities(record(bare, {}))
    assert by_id["#software"] == {
        "@id": "#software",
        "@type": "SoftwareApplication",
        "name": "riffle",
        "version": "1.2.0",
    }
    assert (by_id["#run"]["object"], by_id["#run"]["result"]) == ([], [])
    with_a_file = replace(bare, inputs=[Input("lists.txt", "ff" * 32, kind="File")])
    assert entities(record(with_a_file, {}))["#sha256-" + "ff" * 32] == {
        "@id": "#sha256-" + "ff" * 32,
        "@type": "File",
        "name": "lists.txt",
        "sha256": "ff" * 32,
    }


def test_the_platform_is_the_interpreter_and_the_system_and_never_the_machine_s_name():
    assert this_platform().startswith(
        f"{platform.python_implementation()} {platform.python_version()}, "
    )
    assert not platform.node() or platform.node() not in this_platform()


def test_a_run_s_id_is_the_same_whatever_order_its_keys_and_its_parts_are_given_in():
    files = {"pairs.csv": "cc" * 32, "charts/top pairs.svg": "dd" * 32}
    made = record(RUN, files)
    assert list(reversed_keys(made)) != list(made)
    assert run_id(reversed_keys(made)) == run_id(made)
    shuffled = replace(
        RUN, inputs=RUN.inputs[::-1], parameters=dict(reversed(RUN.parameters.items()))
    )
    assert run_id(record(shuffled, dict(reversed(files.items())))) == run_id(made)
    assert run_id(record(replace(RUN, seed=8), files)) != run_id(made)


def test_a_seed_without_its_generator_and_a_number_json_would_change_are_refused():
    with pytest.raises(ValueError, match="names the generator"):
        record(replace(RUN, generator=""), {})
    for changes in (
        {"seed": 2**53},
        {"parameters": {"rate": float("nan")}},
        {"parameters": {"cut": {"top": 8}}},
    ):
        with pytest.raises(ValueError, match="a number JSON holds exactly"):
            record(replace(RUN, **changes), {})
    assert entities(
        record(replace(RUN, parameters={"formats": ["modern", "legacy"]}), {})
    )["#parameter-formats"]["value"] == ["modern", "legacy"]


def test_the_record_is_written_beside_the_outputs_and_into_the_store_under_the_run_s_id(
    tmp_path,
):
    folder, data = outputs(tmp_path / "out"), tmp_path / "data"
    name = write(RUN, folder, data)
    kept = data / "runs" / name / RECORD
    assert kept.read_bytes() == (folder / RECORD).read_bytes()
    assert (
        name
        == hashing.sha256(kept)
        == run_id(json.loads(kept.read_text(encoding="utf-8")))
    )
    assert [path.name for path in (data / "runs" / name).iterdir()] == [RECORD]
    assert verify(folder, name) == [] and verify(kept.parent, name, outputs=False) == []


def test_the_outputs_are_every_file_under_the_folder_but_the_record_and_hidden_files(
    tmp_path,
):
    folder = outputs(tmp_path / "out")
    (folder / ".DS_Store").write_bytes(b"\x00")
    write(RUN, folder, tmp_path / "data")
    assert digests(folder) == {
        "charts/top pairs.svg": hashing.sha256(b"<svg/>"),
        "pairs.csv": hashing.sha256(b"a,b,similarity\n"),
    }


def test_a_run_s_id_ignores_where_it_is_written_and_changes_with_an_output_s_bytes(
    tmp_path,
):
    here = write(RUN, outputs(tmp_path / "here" / "out"), tmp_path / "here" / "data")
    there = write(
        RUN, outputs(tmp_path / "there" / "deeper" / "out"), tmp_path / "there" / "data"
    )
    changed = outputs(tmp_path / "changed")
    (changed / "pairs.csv").write_text("a,b,similarity\nx,y,0.5\n", encoding="utf-8")
    assert here == there
    assert write(RUN, changed, tmp_path / "here" / "data") != here


def test_verification_names_the_output_changed_or_gone_and_a_record_of_another_run(
    tmp_path,
):
    folder = outputs(tmp_path / "out")
    name = write(RUN, folder, tmp_path / "data")
    old = hashing.sha256(folder / "pairs.csv")
    (folder / "pairs.csv").write_text("a,b,similarity\nx,y,0.9\n", encoding="utf-8")
    (folder / "charts" / "top pairs.svg").unlink()
    new = hashing.sha256(folder / "pairs.csv")
    assert verify(folder, name) == [
        "charts/top pairs.svg is missing",
        f"pairs.csv has the SHA-256 {new}; the record says {old}",
    ]
    # A record edited to agree with the changed file is no longer the run that was
    # cited.
    edited = (folder / RECORD).read_text(encoding="utf-8").replace(old, new)
    (folder / RECORD).write_text(edited, encoding="utf-8")
    assert verify(folder, name, outputs=False) == [
        f"the record in {folder} is run {run_id(json.loads(edited))}, not run {name}"
    ]


def test_a_record_written_another_way_is_still_the_same_run(tmp_path):
    folder = outputs(tmp_path / "out")
    name = write(RUN, folder, tmp_path / "data")
    made = json.loads((folder / RECORD).read_text(encoding="utf-8"))
    (folder / RECORD).write_text(
        json.dumps(reversed_keys(made), indent=2), encoding="utf-8"
    )
    assert verify(folder, name) == []


def test_a_folder_without_a_record_or_with_one_that_reaches_outside_it_cannot_be_read(
    tmp_path,
):
    with pytest.raises(Unreadable, match="is not there"):
        verify(tmp_path, "00" * 32)
    (tmp_path / RECORD).write_text(
        json.dumps(record(RUN, {"../secret": "cc" * 32})), encoding="utf-8"
    )
    with pytest.raises(Unreadable, match="outside the run's folder"):
        verify(tmp_path, "00" * 32)
    for other in ("[]", "{}"):
        (tmp_path / RECORD).write_text(other, encoding="utf-8")
        with pytest.raises(Unreadable, match="is not a run record"):
            verify(tmp_path, "00" * 32)


def test_pinning_copies_a_run_s_outputs_beside_its_record_in_the_store(tmp_path):
    folder, data = outputs(tmp_path / "out"), tmp_path / "data"
    name = write(RUN, folder, data)
    kept = pin(folder, data)
    assert kept == data / "runs" / name
    assert verify(kept, name) == []
    assert (kept / "charts" / "top pairs.svg").read_bytes() == b"<svg/>"


def test_a_run_whose_outputs_changed_or_that_the_store_never_held_is_not_pinned(
    tmp_path,
):
    folder, data = outputs(tmp_path / "out"), tmp_path / "data"
    name = write(RUN, folder, data)
    (folder / "pairs.csv").write_text("changed", encoding="utf-8")
    with pytest.raises(
        RiffleError, match=f"run {name} is not pinned: pairs.csv has the SHA-256"
    ):
        pin(folder, data)
    assert [path.name for path in (data / "runs" / name).iterdir()] == [RECORD]
    with pytest.raises(Unreadable, match="is not there"):
        pin(outputs(tmp_path / "elsewhere"), data)
    write(replace(RUN, seed=8), tmp_path / "elsewhere", tmp_path / "other data")
    with pytest.raises(Unreadable, match="is not there"):
        pin(tmp_path / "elsewhere", data)
