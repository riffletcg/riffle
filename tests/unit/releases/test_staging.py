import json
import re
import shutil
from datetime import UTC, date, datetime

import jsonschema
import pyarrow as pa
import pyarrow.parquet as pq
import pytest

from riffle import build, pictures
from riffle.common import files, hashing
from riffle.common.errors import Unreadable
from riffle.releases import reading, staging, validation
from tests.unit.releases.support import (
    CODE,
    PLATFORM,
    REGISTER,
    WIZARDS,
    attempts,
    curated,
    everything,
    priced,
    schema,
    synthetic,
)


def manifest(staged: staging.Staged) -> dict:
    return json.loads((staged.path / "manifest.json").read_text())


def test_the_first_release_is_major_zero_on_its_build_s_day_and_meets_its_contract(
    at,
):
    (staged,) = at.stage(at.first).staged
    held = manifest(staged)

    assert (staged.version, staged.channel) == ("0.20261201.0", "latest")
    assert staged.path == at.root / "releases" / "catalog" / "0.20261201.0"
    jsonschema.Draft202012Validator(
        json.loads((files.CONTRACTS / validation.MANIFEST).read_text())
    ).validate(held)
    assert "predecessor" not in held and "doi" not in held


def test_the_release_names_the_code_platform_and_lockfile_its_build_s_manifest_records(
    at,
):
    (staged,) = at.stage(at.first).staged
    held = manifest(staged)["environment"]

    assert held["code"] == {
        "repository": "https://github.com/riffletcg/riffle",
        "tag": CODE["tag"],
        "commit": CODE["commit"],
    }
    assert set(held["platform"]) == set(PLATFORM)
    assert len(held["lockfile_sha256"]) == 64


@pytest.mark.parametrize(
    ("part", "change", "said"),
    [
        ("environment", {"image": None}, "outside a container image"),
        ("code", {"commit": None, "tag": None}, "outside a checkout"),
        ("code", {"tag": None}, "no tag points at the build's commit"),
    ],
)
def test_a_build_with_no_image_commit_or_tag_is_never_released(part, change, said):
    built = {
        "build_id": "b",
        "code": CODE,
        "environment": {
            "image": "i",
            "threads": 1,
            "platform": PLATFORM,
            "lockfile_sha256": None,
        },
        "engine": {},
        "parquet": {},
        "curation": {"commit": None},
    }
    built[part] = built[part] | change

    with pytest.raises(staging.Refused, match=said):
        staging.environment(built)


def test_sha256sums_lists_every_file_but_itself_and_each_digest_holds(at):
    (staged,) = at.stage(at.first).staged
    listed = reading.sums((staged.path / "SHA256SUMS").read_bytes())
    present = {
        path.relative_to(staged.path).as_posix()
        for path in staged.path.rglob("*")
        if path.is_file()
    }

    assert set(listed) == present - {"SHA256SUMS"}
    _held, checked, layout = reading.contents(
        lambda path: (
            (staged.path / path).read_bytes()
            if (staged.path / path).is_file()
            else None
        )
    )
    assert set(checked) == set(listed) and layout == "tree"


def test_the_readme_s_cosign_command_names_the_channel_s_identity_quoted_for_a_shell(
    at,
):
    (staged,) = at.stage(at.first).staged
    readme = (staged.path / "README.md").read_text()

    assert (
        "cosign verify-blob --bundle SHA256SUMS.sigstore.json "
        "--certificate-identity-regexp "
        r"'^https://github\.com/riffletcg/riffle/\.github/workflows/release\.yml"
        r"@(?:refs/heads/main)$' "
        "--certificate-oidc-issuer https://token.actions.githubusercontent.com "
        "SHA256SUMS"
    ) in readme
    assert (
        manifest(staged)["signatures"]["provenance.intoto.json"]
        == "provenance.intoto.json.sigstore.json"
    )


def test_the_gate_writes_the_permissions_it_applied_and_each_source_s_attribution(at):
    (staged,) = at.stage(at.first).staged
    held = manifest(staged)

    assert held["permissions"] == [
        {
            "source": "scryfall",
            "permission": "release",
            "register_row": "scryfall-2026-11-04",
        }
    ]
    (scryfall,) = held["attributions"]
    assert scryfall["text"] == REGISTER["scryfall"]["attribution"] and scryfall[
        "notices"
    ] == [WIZARDS]
    assert "printings.collector_number" in scryfall["columns"] or any(
        c.startswith("printings.") for c in scryfall["columns"]
    )
    for name in ("README.md", "datasheet.md"):
        assert WIZARDS in (staged.path / name).read_text()


def test_with_no_register_only_riffle_s_own_tables_stage_and_refusals_name_sources(
    at,
):
    made = at.stage(at.first, register={})
    (staged,) = made.staged
    tables = {each["table"] for each in manifest(staged)["tables"]}

    assert not made.registered
    assert {"games", "formats"} <= tables and "printings" not in tables
    assert made.refused["printings"] == "scryfall does not let it be released"
    assert manifest(staged)["coverage"]["excluded"][0]["source"] == "scryfall"


def test_a_source_that_may_only_be_shown_sends_its_tables_to_the_private_channel(
    at,
):
    shown = REGISTER | {"scryfall": REGISTER["scryfall"] | {"redistribute": "no"}}
    made = at.stage(at.first, register=shown)
    private = next(each for each in made.staged if each.channel == "private")
    public = next(each for each in made.staged if each.channel == "latest")

    assert private.path == at.root / "releases" / "private" / "catalog" / "0.20261201.0"
    assert "printings" in {each["table"] for each in manifest(private)["tables"]}
    assert "printings" not in {each["table"] for each in manifest(public)["tables"]}
    assert manifest(private)["permissions"] == [
        {
            "source": "scryfall",
            "permission": "show",
            "register_row": "scryfall-2026-11-04",
        }
    ]
    assert manifest(public)["permissions"] == []


def test_the_private_dataset_is_never_staged(at):
    with pytest.raises(staging.Refused, match="never released"):
        at.stage(at.first, "private")


def test_an_item_s_file_holds_its_printings_products_and_the_game_s_printing_rows(at):
    (staged,) = at.stage(at.first).staged
    printings = pq.read_table(staged.path / "printings.parquet").to_pylist()
    first = printings[0]
    item = json.loads((staged.path / "items" / f"{first['item_id']}.json").read_text())
    own = {
        each["product_id"] for each in printings if each["item_id"] == first["item_id"]
    }

    assert {each["product_id"] for each in item["printings"]} == own
    assert {each["product_id"] for each in item["products"]} == own
    assert {each["product_id"] for each in item["mtg_printings"]} == own


def test_a_set_s_file_holds_its_printings_by_the_set_each_printing_names(at):
    (staged,) = at.stage(at.first).staged
    printings = pq.read_table(staged.path / "printings.parquet").to_pylist()
    first = next(each for each in printings if each["set_id"] is not None)
    held = json.loads((staged.path / "sets" / f"{first['set_id']}.json").read_text())

    assert all(each["set_id"] is not None for each in printings)
    assert {each["product_id"] for each in held["printings"]} == {
        each["product_id"] for each in printings if each["set_id"] == first["set_id"]
    }


def test_each_item_and_set_gets_a_json_file_and_each_flat_table_a_csv_copy(at):
    (staged,) = at.stage(at.first).staged
    items = pq.read_table(staged.path / "items.parquet").to_pylist()
    first = json.loads(
        (staged.path / "items" / f"{items[0]['item_id']}.json").read_text()
    )

    assert first["items"][0]["item_id"] == items[0]["item_id"]
    assert (
        len(list((staged.path / "sets").glob("*.json")))
        == pq.read_table(staged.path / "sets.parquet").num_rows
    )
    assert (staged.path / "printings.csv").exists() or (
        staged.path / "sets.csv"
    ).exists()


def test_the_second_day_s_release_names_its_predecessor_and_classes_what_changed(at):
    at.stage(at.first)
    (staged,) = at.stage(at.second).staged
    held = manifest(staged)
    difference = json.loads((staged.path / "diff.json").read_text())

    assert staged.version == "0.20261202.0" and held["predecessor"] == "0.20261201.0"
    assert held["diff"]["against"] == "0.20261201.0"
    assert difference["tables"]["items"]["changed"][0]["reason"] == "world"
    assert difference["tables"]["sets"]["schema"]["class"] == "none"
    changelog = (staged.path / "CHANGELOG.md").read_text()
    assert "### Added" in changelog and "### Changed" in changelog


def test_a_second_release_of_one_build_on_one_day_counts_up_and_changes_nothing(at):
    at.stage(at.second)
    (again,) = at.stage(at.second).staged

    assert again.version == "0.20261202.1"
    assert "No row and no schema changed." in (again.path / "CHANGELOG.md").read_text()


def test_a_deposit_holds_one_archive_per_table_written_the_same_way_every_time(
    at, tmp_path
):
    (one,) = at.stage(at.first, deposit=at.publisher.zenodo).staged
    archives = manifest(one)["deposit"]["archives"]
    staging.discard(one)
    (two,) = at.stage(at.first, deposit=at.publisher.zenodo).staged

    assert one.channel == "deposit" and manifest(two)["doi"].startswith("10.5072/")
    assert {each["path"]: each["sha256"] for each in archives} == {
        each["path"]: each["sha256"] for each in manifest(two)["deposit"]["archives"]
    }
    assert two.version == "0.20261201.1"


def _metagame(root, at, **fed):
    events = schema(["event_id"], event_id=pa.string(), source=pa.string())
    shares = schema(
        ["archetype"], archetype=pa.string(), n=pa.int32(), share=pa.float64()
    )
    tables = {
        "events": (
            [{"event_id": "e1", "source": "topdeck"}],
            events,
            fed.get("events", ["topdeck", "mtgo.com"]),
        ),
        "shares": (
            [{"archetype": "burn", "n": 40, "share": 0.25}],
            shares,
            ["topdeck"],
        ),
    }
    inputs = [
        {
            "source": "topdeck",
            "feed": "events",
            "stamp": "2026-12-01T10:00:00Z",
            "sha256": "1" * 64,
        },
        {
            "source": "mtgo.com",
            "feed": "decklists",
            "stamp": "2026-12-01T11:00:00Z",
            "sha256": "2" * 64,
        },
    ]
    return synthetic(root, "metagame", tables, inputs, at)


METAGAME = {
    "topdeck": {
        "source": "topdeck",
        "redistribute": "yes",
        "attribution": "Tournament data from TopDeck.gg.",
    },
    "mtgo.com": {
        "source": "mtgo.com",
        "redistribute": "no",
        "datasets": {"metagame": {"internal": True}},
    },
}


def test_a_metagame_release_leaves_out_every_source_kept_internal_and_names_it_nowhere(
    at,
):
    built = _metagame(at.root, datetime(2026, 12, 1, 12, tzinfo=UTC))
    made = at.stage(built, "metagame", register=METAGAME)
    (staged,) = made.staged

    assert made.left_out == ("events",) and not made.refused
    assert [each["table"] for each in manifest(staged)["tables"]] == ["shares"]
    assert b"mtgo" not in everything(staged)


def test_a_table_that_names_a_person_is_refused(at):
    players = schema(["player_id"], player_id=pa.string(), handle=pa.string())
    shares = schema(["archetype"], archetype=pa.string(), n=pa.int32())
    built = synthetic(
        at.root,
        "metagame",
        {
            "players": ([{"player_id": "p", "handle": "someone"}], players, []),
            "shares": ([{"archetype": "burn", "n": 3}], shares, []),
        },
        [],
        datetime(2026, 12, 1, 12, tzinfo=UTC),
    )
    made = at.stage(built, "metagame", register=METAGAME)

    assert made.refused == {"players": "it names a person (handle)"}
    assert b"someone" not in everything(made.staged[0])


def _consented(root, at, cells):
    held = schema(
        ["item_id"],
        item_id=pa.string(),
        games=pa.int32(),
        basis=pa.string(),
        contributors=pa.int32(),
        top_share=pa.float64(),
    )
    rows = [
        {
            "item_id": name,
            "games": 100,
            "basis": basis,
            "contributors": count,
            "top_share": top,
        }
        for name, basis, count, top in cells
    ]
    return synthetic(
        root,
        "metagame",
        {"card_performance": (rows, held, ["consented"])},
        [
            {
                "source": "consented",
                "feed": "games",
                "stamp": at.strftime("%Y-%m-%dT%H:%M:%SZ"),
                "sha256": "3" * 64,
            }
        ],
        at,
    )


def test_a_consented_release_publishes_only_cells_of_enough_contributors_none_dominant(
    at,
):
    register = {"consented": {"source": "consented", "redistribute": "yes"}}
    built = _consented(
        at.root,
        datetime(2026, 12, 1, 12, tzinfo=UTC),
        [
            ("kept", "consented", 12, 0.3),
            ("few", "consented", 5, 0.3),
            ("dominated", "consented", 12, 0.6),
            ("public", "published", None, None),
        ],
    )
    (staged,) = at.stage(built, "metagame", register=register).staged

    kept = [
        row["item_id"]
        for row in pq.read_table(staged.path / "card_performance.parquet").to_pylist()
    ]
    assert kept == ["kept", "public"]
    assert manifest(staged)["consented_cells"] == {
        "min_contributors": 10,
        "max_contributor_share": 0.5,
        "difference_check": True,
        "suppressed": 2,
    }


def test_a_cell_changed_since_the_last_release_by_too_few_contributors_is_suppressed(
    at,
):
    register = {"consented": {"source": "consented", "redistribute": "yes"}}
    first = _consented(
        at.root,
        datetime(2026, 12, 1, 12, tzinfo=UTC),
        [("small", "consented", 12, 0.3), ("large", "consented", 12, 0.3)],
    )
    at.stage(first, "metagame", register=register)
    second = _consented(
        at.root,
        datetime(2026, 12, 2, 12, tzinfo=UTC),
        [("small", "consented", 15, 0.3), ("large", "consented", 25, 0.3)],
    )
    (staged,) = at.stage(second, "metagame", register=register).staged

    kept = [
        row["item_id"]
        for row in pq.read_table(staged.path / "card_performance.parquet").to_pylist()
    ]
    assert kept == ["large"]


def test_a_curation_only_change_is_a_correction_and_one_from_new_captures_is_the_world(
    at,
):
    shares = schema(["archetype"], archetype=pa.string(), share=pa.float64())
    register = {"topdeck": {"source": "topdeck", "redistribute": "yes"}}
    capture = {
        "source": "topdeck",
        "feed": "events",
        "stamp": "2026-12-01T10:00:00Z",
        "sha256": "1" * 64,
    }
    later = capture | {"stamp": "2026-12-02T10:00:00Z", "sha256": "4" * 64}

    def built(day, share, inputs):
        rows = [{"archetype": "burn", "share": share}]
        return synthetic(
            at.root,
            "metagame",
            {"shares": (rows, shares, ["topdeck"])},
            inputs,
            datetime(2026, 12, day, 12, tzinfo=UTC),
        )

    at.stage(built(1, 0.2, [capture]), "metagame", register=register)
    (fixed,) = at.stage(built(2, 0.3, [capture]), "metagame", register=register).staged
    (moved,) = at.stage(
        built(3, 0.4, [capture, later]), "metagame", register=register
    ).staged

    reasons = [
        json.loads((each.path / "diff.json").read_text())["tables"]["shares"][
            "changed"
        ][0]["reason"]
        for each in (fixed, moved)
    ]
    assert reasons == ["correction", "world"]


def test_a_market_release_gives_each_item_the_newest_day_of_its_printings_prices(
    tmp_path,
):
    source, which = priced()
    root = tmp_path / "data"
    shutil.copytree(source, root, symlinks=True)
    register = {
        each["source"]: {"source": each["source"], "redistribute": "yes"}
        for each in build.manifest(which, root=root)["inputs"]
    }
    (staged,) = staging.stage(
        which,
        "market",
        attempts=attempts(root),
        root=root,
        curated=curated(tmp_path / "curation", "market"),
        register=register,
    ).staged
    item_of = {
        row["product_id"]: row["item_id"]
        for row in build.read(which, "catalog", "printings", root=root).to_pylist()
    }
    prices = pq.read_table(staged.path / "prices.parquet").to_pylist()
    newest: dict[str, date] = {}
    for row in prices:
        newest[row["product_id"]] = max(
            row["date"], newest.get(row["product_id"], row["date"])
        )
    expected: dict[str, list[dict]] = {}
    for row in prices:
        if row["date"] == newest[row["product_id"]] and row["product_id"] in item_of:
            expected.setdefault(item_of[row["product_id"]], []).append(
                hashing.plain(row)
            )

    assert len({row["date"] for row in prices}) > 1 and expected
    for item, rows in expected.items():
        assert (
            json.loads((staged.path / "items" / f"{item}.json").read_text())["prices"]
            == rows
        )


def test_a_release_that_would_hold_a_picture_is_refused_and_nothing_is_staged(
    at, monkeypatch
):
    grouped = staging._grouped
    monkeypatch.setattr(
        staging,
        "_grouped",
        lambda *given: (
            grouped(*given) | {"items/art.png": b"\x89PNG\r\n\x1a\n" + bytes(8)}
        ),
    )

    with pytest.raises(pictures.Leaked, match=re.escape("items/art.png")):
        at.stage(at.first)
    assert list((at.root / "releases" / "catalog").iterdir()) == []


def test_an_unbuilt_or_undescribed_dataset_is_refused_only_a_staged_folder_is_removed(
    at,
):
    with pytest.raises(staging.Refused, match="no build holds"):
        at.stage("current", "metagame")
    with pytest.raises(staging.Refused, match="holds no table of metagame"):
        at.stage(at.first, "metagame")
    (at.curated / "datasets" / "catalog.toml").unlink()
    with pytest.raises(staging.Refused, match="has no description"):
        at.stage(at.first)
    with pytest.raises(Unreadable, match="is not a staged release"):
        staging.discard(
            staging.Staged("catalog", "0.20261201.0", "latest", at.root / "nowhere")
        )
