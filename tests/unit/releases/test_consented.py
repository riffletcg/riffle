"""The first consented release, from the games people shared.

The games are kept privately, built into cells, and gated by count.
"""

import json
from datetime import UTC, datetime, timedelta
from functools import cache
from pathlib import Path

import pyarrow.parquet as pq
import pytest

from riffle import build
from riffle.captures import places
from riffle.captures.writing import COLLECTOR, Writer
from riffle.common import files
from riffle.releases import staging
from tests.build.support import copied, scratch
from tests.unit.captures.support import fetched
from tests.unit.releases.support import attempts, curated, tagged

FEED = "https://api.riffle.gg/v1/consented/games"
AT = datetime(2026, 12, 1, 18, tzinfo=UTC)
REGISTER = {"consented": {"source": "consented", "redistribute": "yes"}}


def game(
    row: int,
    contributor: str,
    won: bool,
    seen: list[str],
    opening: list[str] | None = None,
) -> dict:
    return {
        "row_id": f"r{row}",
        "consent_version": "1",
        "contributor": contributor,
        "game_id": "mtg",
        "format": "premodern",
        "played_on": "2026-12-01",
        "won": won,
        "deck": ["bolt", "few", "dominated", "island"],
        "opening": opening or [],
        "drawn": seen,
    }


def shared() -> list[dict]:
    """Return the games people shared.

    Twelve people saw bolt, three saw few, and one person made most of dominated's.
    """
    games = [
        game(n, f"c{n}", n % 3 != 0, ["bolt", "dominated"] if n < 12 else ["bolt"])
        for n in range(12)
    ]
    games += [game(20 + n, f"c{n}", True, ["few"], ["few"]) for n in range(3)]
    games += [game(40 + n, "c0", False, ["dominated"]) for n in range(20)]
    return games


def captured(*feeds: list[dict]) -> tuple[Path, str]:
    """Keep each reading of the feed as a private capture, an hour apart; build once."""
    root = scratch("riffle-consented-")
    with Writer(files.layout(root), "consented", places.PRIVATE, COLLECTOR) as writer:
        for hours, rows in enumerate(feeds):
            at = AT + timedelta(hours=hours)
            body = json.dumps({"rows": rows}).encode()
            writer.exchange("games", fetched(FEED, body, at), at, at)
    done = AT + timedelta(hours=len(feeds))
    return root, tagged(root, ["metagame"], clock=lambda: done)


@cache
def built() -> tuple[Path, str]:
    """Keep the shared games as a private capture; build the metagame dataset once."""
    return captured(shared())


def cells(made: tuple[Path, str] | None = None) -> dict[str, dict]:
    root, made_id = made or built()
    return {
        row["item_id"]: row
        for row in build.read(
            made_id, "metagame", "card_performance", root=root
        ).to_pylist()
    }


def test_each_card_s_cell_counts_its_games_contributors_and_the_top_one_s_share():
    bolt, dominated = cells()["bolt"], cells()["dominated"]

    assert (bolt["games"], bolt["contributors"], bolt["basis"]) == (12, 12, "consented")
    assert bolt["gih_wr"] == pytest.approx(8 / 12)
    assert bolt["top_share"] == pytest.approx(1 / 12)
    assert (dominated["games"], dominated["contributors"]) == (32, 12)
    assert dominated["top_share"] == pytest.approx(21 / 32)


def test_a_contributor_who_stops_sharing_is_gone_from_the_next_build():
    """The feed is read whole each time, so a build reads only the newest reading."""
    stayed = [game for game in shared() if game["contributor"] != "c5"]

    bolt = cells(captured(shared(), stayed))["bolt"]

    assert (bolt["games"], bolt["contributors"]) == (11, 11)


def test_once_everyone_stops_sharing_the_next_build_has_nothing_of_theirs():
    assert cells(captured(shared(), [])) == {}


def test_each_rate_carries_its_interval_and_method_and_unknown_stays_empty():
    bolt, few = cells()["bolt"], cells()["few"]

    assert bolt["interval_low"] < bolt["gih_wr"] < bolt["interval_high"]
    assert (bolt["method"], bolt["method_version"], bolt["period"]) == (
        "games-in-hand",
        "1",
        "2026-12",
    )
    assert bolt["oh_wr"] is None
    assert (few["oh_wr"], few["interval_high"]) == (1.0, 1.0)
    assert "island" not in cells()


def test_the_release_holds_only_cells_with_enough_contributors_none_of_them_dominant(
    tmp_path,
):
    source, made = built()
    root = copied(source)
    assert build.read(made, "metagame", "card_performance", root=root).num_rows == 3

    done = staging.stage(
        made,
        "metagame",
        attempts=attempts(root),
        root=root,
        curated=curated(tmp_path / "curation", "metagame"),
        register=REGISTER,
        clock=lambda: AT + timedelta(hours=2),
    )
    (release,) = done.staged
    kept = (
        pq.read_table(release.path / "card_performance.parquet")
        .column("item_id")
        .to_pylist()
    )
    manifest = json.loads((release.path / "manifest.json").read_text())

    assert kept == ["bolt"]
    assert manifest["consented_cells"]["suppressed"] == 2
    assert b"c0" not in (release.path / "card_performance.parquet").read_bytes()
