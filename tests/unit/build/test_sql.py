import duckdb

from riffle.build import sql


def test_quoted_text_and_names_reach_duckdb_as_they_were_written():
    text, name = 'it\'s "odd"', 'a "column"'
    database = duckdb.connect()
    found = database.sql(
        f"select {sql.literal(text)} as {sql.identifier(name)}"
    ).to_arrow_table()
    assert found.column_names == [name]
    assert found.column(0).to_pylist() == [text]
