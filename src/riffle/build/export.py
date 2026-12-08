"""Write a built table as Parquet so that the same rows give the same bytes.

Each table is digested twice.

A table is read from the build's database in the order of its key, cast to the Arrow
schema its contract gives, and written with every setting of the writer pinned here. The
settings go in the manifest, so a file can be made again as it was.

Each table has two digests. ``sha256`` is of the file, and is equal only where the
engine that wrote it is the same. ``content_sha256`` is of the rows: each row in key
order as canonical JSON, a line each, with a date, a time, and a decimal written as
text. It is equal wherever the rows are, whatever wrote the file.
"""

import hashlib
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import duckdb
import pyarrow as pa
import pyarrow.parquet as pq

from riffle.build import contracts
from riffle.build.project import Model
from riffle.common import hashing

SETTINGS: dict[str, Any] = {
    "version": "2.6",
    "data_page_version": "1.0",
    "compression": "zstd",
    "compression_level": 3,
    "use_dictionary": True,
    "write_statistics": True,
    "write_page_index": False,
    "row_group_size": 1 << 17,
    "data_page_size": 1 << 20,
    "store_schema": True,
}
"""How every table is written. A change here changes every file's bytes and no row."""


@dataclass(frozen=True)
class Table:
    """One kept table: where it is in its build, its size, and its two digests."""

    dataset: str
    table: str
    path: str
    rows: int
    bytes: int
    sha256: str
    """The SHA-256 of the Parquet file."""
    content_sha256: str
    """The SHA-256 of the rows in key order, each written as canonical JSON."""
    schema_version: int


def content(table: pa.Table) -> str:
    """Return the digest of a table's rows, in the order given."""
    digest = hashlib.sha256()
    for batch in table.to_batches():
        for row in batch.to_pylist():
            digest.update(hashing.canonical(hashing.plain(row)) + b"\n")
    return digest.hexdigest()


def write(database: duckdb.DuckDBPyConnection, model: Model, folder: Path) -> Table:
    """Write one released table under a build's folder, and return what was written."""
    schema = contracts.schema(model)
    columns = ", ".join(f'"{column.name}"' for column in model.columns)
    order = ", ".join(f'"{name}"' for name in model.key)
    rows = database.sql(
        f'select {columns} from "{model.name}" order by {order}'
    ).to_arrow_table()
    rows = rows.cast(schema).combine_chunks()
    path = Path(model.dataset) / f"{model.table}.parquet"
    (folder / path).parent.mkdir(parents=True, exist_ok=True)
    pq.write_table(rows, folder / path, **SETTINGS)
    return Table(
        dataset=model.dataset,
        table=model.table,
        path=str(path),
        rows=rows.num_rows,
        bytes=(folder / path).stat().st_size,
        sha256=hashing.sha256(folder / path),
        content_sha256=content(rows),
        schema_version=model.schema_version,
    )
