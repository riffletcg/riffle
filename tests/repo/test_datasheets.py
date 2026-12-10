"""Give every dataset Riffle releases a datasheet, listed on the datasheets' index."""

from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SHEETS = ROOT / "docs" / "reference" / "datasheets"


def test_every_dataset_has_a_datasheet_the_index_links():
    index = (SHEETS / "README.md").read_text(encoding="utf-8")
    datasets = sorted(
        path.stem for path in (ROOT / "curation" / "datasets").glob("*.toml")
    )

    assert datasets
    assert [name for name in datasets if not (SHEETS / f"{name}.md").is_file()] == []
    assert [name for name in datasets if f"]({name}.md)" not in index] == []
