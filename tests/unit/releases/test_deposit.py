import json

import pytest

from riffle.releases import publishing, reading, rehearsal, zenodo
from riffle.releases.zenodo import Failed, StandIn, Zenodo
from tests.unit.releases.support import TRUST

METADATA = {
    "upload_type": "dataset",
    "title": "t",
    "creators": [{"name": "Keltz, Brandon M."}],
    "description": "d",
}


def deposit(at):
    made = at.stage(at.first, deposit=at.publisher.zenodo)
    return next(each for each in made.staged if each.channel == "deposit")


def reader(at):
    return lambda path: reading.read(
        at.public / path,
        verifier=at.publisher.verifier,
        trust=TRUST,
        seen=at.root / "seen.json",
        now=at.clock(),
    )


def test_the_deposit_lists_nothing_without_its_doi_under_a_failure_after_each_step(
    at,
):
    runs = rehearsal.rehearse(lambda: deposit(at), at.publisher, reader(at))

    assert [run.fail_after for run in runs] == [None, *rehearsal.STEPS]
    assert [
        (run.fail_after, run.after_failure, run.after_recovery)
        for run in runs
        if not run.passed
    ] == []
    assert all(run.failed for run in runs[1:])
    listed = json.loads((at.public / "index.json").read_text())["datasets"]["catalog"]
    published = [
        record for record in at.deposits.records().values() if record["published"]
    ]
    assert len(listed) == len(published) == len(runs)
    assert {each["doi"] for each in listed} == {record["doi"] for record in published}


def test_a_deposit_abandoned_before_publishing_leaves_no_draft_and_takes_its_version(
    at,
):
    staged = deposit(at)

    def fail(step):
        if step == "deposit":
            raise RuntimeError("the line dropped")

    with pytest.raises(publishing.Abandoned, match="stage a new version"):
        publishing.publish(staged, at.publisher, after=fail)

    assert at.deposits.records() == {}
    assert (staged.path.parent / f"{staged.version}.discarded").is_dir()
    assert deposit(at).version == "0.20261201.1"


def test_the_first_doi_is_written_into_each_file_citing_the_release_and_into_the_index(
    at,
):
    staged = deposit(at)
    done = publishing.publish(staged, at.publisher)
    folder = at.public / done.path

    assert done.doi.startswith("10.5072/zenodo.")
    assert f'doi: "{done.doi}"' in (folder / "CITATION.cff").read_text()
    assert (
        done.doi in (folder / "datasheet.md").read_text()
        and done.doi in (folder / "README.md").read_text()
    )
    assert (
        json.loads((folder / "croissant.json").read_text())["identifier"]
        == f"https://doi.org/{done.doi}"
    )
    assert (
        json.loads((folder / "datapackage.json").read_text())["id"]
        == f"https://doi.org/{done.doi}"
    )
    (entry,) = json.loads((at.public / "index.json").read_text())["datasets"]["catalog"]
    assert (entry["channel"], entry["doi"]) == ("deposit", done.doi)


def test_the_copy_at_zenodo_holds_no_folders_and_verifies_from_its_archives(
    at, tmp_path
):
    done = publishing.publish(deposit(at), at.publisher)
    (record,) = [
        int(key) for key, held in at.deposits.records().items() if held["published"]
    ]
    names = at.publisher.zenodo.uploaded(record)
    for name in names:
        (tmp_path / name).write_bytes(at.publisher.zenodo.download(record, name))
    found = reading.read(tmp_path, verifier=at.publisher.verifier, trust=TRUST)

    assert all("/" not in name for name in names) and len(names) <= zenodo.MOST_FILES
    assert found.layout == "deposit" and found.manifest["doi"] == done.doi
    assert "sets.zip" in names and "sets.parquet" not in names


def test_a_second_deposit_is_a_new_version_of_the_first_record_naming_the_first_s_doi(
    at,
):
    first = publishing.publish(deposit(at), at.publisher)
    made = at.stage(at.second, deposit=at.publisher.zenodo)
    second = publishing.publish(
        next(each for each in made.staged if each.channel == "deposit"), at.publisher
    )
    manifest = json.loads((at.public / second.path / "manifest.json").read_text())
    records = at.deposits.records()

    assert (
        manifest["predecessor_doi"] == first.doi
        and manifest["doi"] == second.doi != first.doi
    )
    assert len({record["concept"] for record in records.values()}) == 1


@pytest.fixture
def api(tmp_path):
    stand_in = StandIn(tmp_path / "zenodo")
    return Zenodo(stand_in.base, stand_in.token, transport=stand_in), stand_in


def test_the_stand_in_refuses_what_zenodo_refuses(api):
    client, stand_in = api
    draft = client.reserve(METADATA)

    with pytest.raises(Failed, match="at least one file"):
        client.publish(draft.id)
    client.upload(draft.id, "manifest.json", b"{}")
    assert client.publish(draft.id) == draft.doi
    with pytest.raises(Failed, match="cannot change"):
        client.upload(draft.id, "more.json", b"{}")
    with pytest.raises(Failed, match="cannot be deleted"):
        client.discard(draft.id)
    with pytest.raises(Failed, match="401"):
        Zenodo(stand_in.base, "wrong", transport=stand_in).reserve(METADATA)


def test_a_draft_needs_the_metadata_a_record_needs_before_it_is_published(api):
    client, _stand_in = api
    draft = client.reserve({"title": "only a title"})
    client.upload(draft.id, "manifest.json", b"{}")

    with pytest.raises(Failed, match="lacks upload_type, creators, description"):
        client.publish(draft.id)
