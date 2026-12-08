"""The metagame's aggregates released: a table and a CSV each, gated by source.

A list's cards are in its file.
"""

import json
from datetime import timedelta
from functools import cache
from pathlib import Path
from typing import Any

from riffle.releases import staging
from tests.build import catalog
from tests.build.support import copied
from tests.unit.releases.support import REGISTER, attempts, curated, everything, tagged

AGGREGATES = (
    "archetype_counts",
    "archetype_matchups",
    "archetype_cards",
    "archetype_card_copies",
)


@cache
def built() -> tuple[Path, str]:
    """Build the two days' metagame in an image at a tag, once; read, never changed."""
    root = copied(catalog.STORE, "riffle-aggregates-")
    return root, tagged(
        root, ["metagame"], clock=lambda: catalog.SECOND + timedelta(hours=2)
    )


def staged(folder: Path, mtgo: dict[str, Any]) -> tuple[staging.Staged, dict[str, int]]:
    """Stage the metagame with mtgo.com's register row as given.

    Return it with each table's rows.
    """
    source, made = built()
    root = copied(source)
    done = staging.stage(
        made,
        "metagame",
        attempts=attempts(root),
        root=root,
        curated=curated(folder / "curation", "metagame"),
        register=REGISTER | {"mtgo": {"source": "mtgo"} | mtgo},
        clock=lambda: catalog.SECOND + timedelta(hours=3),
    )
    (release,) = done.staged
    manifest = json.loads((release.path / staging.NAME).read_text())
    return release, {entry["table"]: entry["rows"] for entry in manifest["tables"]}


def test_each_aggregate_and_a_lists_cards_are_release_tables_with_a_csv_beside_each(
    tmp_path,
):
    release, tables = staged(tmp_path, {"redistribute": "yes"})

    for name in (*AGGREGATES, "list_cards"):
        assert (release.path / f"{name}.parquet").is_file(), name
        assert (release.path / f"{name}.csv").is_file(), name
    assert tables["list_cards"] == tables["entries"]
    assert min(tables[name] for name in AGGREGATES if name != "archetype_matchups") > 0


def test_a_lists_file_holds_each_of_its_lines_with_the_cards_type_and_cost(tmp_path):
    release, _tables = staged(tmp_path, {"redistribute": "yes"})

    for path in sorted((release.path / "lists").glob("*.json")):
        held = json.loads(path.read_text())
        assert [row["line"] for row in held["list_cards"]] == [
            row["line"] for row in held["entries"]
        ]
        assert {"type_line", "cost", "cost_value"} <= set(held["list_cards"][0])


def test_an_aggregate_keeps_no_row_of_a_source_kept_internal_and_names_it_nowhere(
    tmp_path,
):
    release, tables = staged(tmp_path, {"internal": True})

    assert (tables["archetype_cards"], tables["archetype_card_copies"]) == (0, 0)
    assert "archetype_counts" not in tables and "list_cards" not in tables
    assert b"mtgo" not in everything(release)
