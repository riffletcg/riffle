"""A publisher's rules text in a release only where its source's register row allows."""

import pyarrow as pa

from riffle.releases import texts

DOCUMENTS = pa.table(
    {
        "document_id": ["cr", "pdf", "other"],
        "text_released": [True, False, True],
        "source": ["wizards", "wizards", "legendstory"],
    }
)
SECTIONS = pa.table(
    {
        "document_id": ["cr", "cr", "other", "other", "pdf"],
        "section": ["1", "1.1", "1", "1.1", "1"],
        "heading": ["Teapots", "", "Kettles", "", "Arriving"],
        "text": [None, "A teapot pours.", None, "A kettle boils.", None],
        "spoken_text": [None, "A teapot pours.", None, None, None],
    }
)
TERMS = pa.table(
    {
        "document_id": ["cr", "other"],
        "term": ["Teapot", "Kettle"],
        "text": ["A pot.", "A pot too."],
    }
)
REGISTER = {"wizards": {"text_released": True}, "legendstory": {"redistribute": "yes"}}


def gated(**tables) -> dict[str, pa.Table]:
    return texts.gated(
        tables, lambda source: texts.allowed(REGISTER, source, "catalog")
    )


def test_a_document_keeps_text_where_its_file_gave_it_and_its_sources_row_allows_it():
    found = gated(documents=DOCUMENTS)

    assert found["documents"].column("text_released").to_pylist() == [
        True,
        False,
        False,
    ]


def test_text_the_register_disallows_is_dropped_with_sections_that_had_nothing_else():
    found = gated(documents=DOCUMENTS, document_sections=SECTIONS, glossary_terms=TERMS)

    assert found["document_sections"].select(
        ["document_id", "section", "text"]
    ).to_pylist() == [
        {"document_id": "cr", "section": "1", "text": None},
        {"document_id": "cr", "section": "1.1", "text": "A teapot pours."},
        {"document_id": "other", "section": "1", "text": None},
        {"document_id": "pdf", "section": "1", "text": None},
    ]
    assert found["glossary_terms"].column("text").to_pylist() == ["A pot.", None]


def test_text_of_documents_not_released_is_dropped_and_a_field_keeps_its_metadata():
    described = SECTIONS.cast(
        SECTIONS.schema.set(
            3, SECTIONS.schema.field("text").with_metadata({"origin": "riffle"})
        )
    )

    found = gated(document_sections=described)

    assert (
        found["document_sections"].column("text").null_count
        == found["document_sections"].num_rows
    )
    assert found["document_sections"].schema.field("text").metadata == {
        b"origin": b"riffle"
    }
    assert "documents" not in found
