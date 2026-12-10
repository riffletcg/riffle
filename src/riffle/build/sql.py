"""Text and names in DuckDB's SQL, quoted so that no character changes a statement."""


def literal(value: str) -> str:
    """Quote text as a string literal."""
    return "'" + value.replace("'", "''") + "'"


def identifier(value: str) -> str:
    """Quote a name as an identifier, such as a column's."""
    return '"' + value.replace('"', '""') + '"'
