"""The text gate for a publisher's rules text in a release.

The text goes in only where its source's register row allows it.

A build holds the text of each rules document whose file gives it. Releasing that text
is a right of its own, apart from releasing the rest of the catalog: a source's row in
the rights register grants it with ``text_released = true``, and a row without it, or no
row, does not. A release keeps every document with the publisher's address, every
heading, and every glossary term. Where the source does not allow the text, it leaves
the text out, says so in ``documents.text_released``, and leaves out each section that
had text and no heading of its own, since nothing of it could be shown.
"""

from collections.abc import Callable, Mapping
from pathlib import Path
from typing import Any

import pyarrow as pa
import pyarrow.compute as pc
import pyarrow.parquet as pq

from riffle.releases import rights

DOCUMENTS, SECTIONS = "documents", "document_sections"
RELEASED, SOURCE, KEY, HEADING = "text_released", "source", "document_id", "heading"
TEXTS = {SECTIONS: ("text", "spoken_text"), "glossary_terms": ("text",)}
"""The tables that hold a document's text, each with the columns that hold it."""


def allowed(
    register: Mapping[str, Mapping[str, Any]], source: str, dataset: str
) -> bool:
    """Say whether a source's register row lets a release hold its documents' text.

    The answer is for a release of the dataset given.
    """
    return rights.row(register, source, dataset).get(RELEASED) is True


def _set(rows: pa.Table, name: str, values: pa.Array | pa.ChunkedArray) -> pa.Table:
    """Replace a column's values, keeping its field and the table's metadata."""
    at = rows.schema.get_field_index(name)
    return rows.set_column(at, rows.schema.field(at), values)


def gated(
    tables: Mapping[str, Path | pa.Table], allows: Callable[[str], bool]
) -> dict[str, pa.Table]:
    """Return the release's tables that hold rules text.

    The text is kept only where its source allows it.

    A table of text whose documents are not in the release keeps none of it.

    Args:
        tables: The release's tables by name, each as a file or as rows; only those the
            gate reads are read.
        allows: Whether a source's register row lets its documents' text be released.
    """
    read = {
        name: pq.read_table(held) if isinstance(held, Path) else held
        for name, held in tables.items()
        if name == DOCUMENTS or name in TEXTS
    }
    released: set[str] = set()
    if DOCUMENTS in read:
        documents = read[DOCUMENTS]
        flags = [
            bool(held) and allows(source)
            for held, source in zip(
                documents[RELEASED].to_pylist(),
                documents[SOURCE].to_pylist(),
                strict=True,
            )
        ]
        read[DOCUMENTS] = _set(documents, RELEASED, pa.array(flags, pa.bool_()))
        released = {
            key
            for key, flag in zip(documents[KEY].to_pylist(), flags, strict=True)
            if flag
        }
    for name, columns in TEXTS.items():
        if name in read:
            rows = read[name]
            keep = pa.array(
                [key in released for key in rows[KEY].to_pylist()], pa.bool_()
            )
            if name == SECTIONS:
                bare = pc.and_(pc.is_valid(rows["text"]), pc.equal(rows[HEADING], ""))
                kept = pc.invert(pc.and_(bare, pc.invert(keep)))
                rows, keep = rows.filter(kept), keep.filter(kept)
            for column in columns:
                nothing = pa.nulls(rows.num_rows, rows.schema.field(column).type)
                rows = _set(rows, column, pc.if_else(keep, rows[column], nothing))
            read[name] = rows
    return read
