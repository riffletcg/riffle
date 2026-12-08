"""How Riffle says a count in English, so every message counts the same way."""


def count(n: int, noun: str, plural: str | None = None) -> str:
    """Say a count with its noun, plural unless one: 1 list, 2 lists, 1,204 copies.

    Args:
        n: How many.
        noun: The noun for one.
        plural: The noun for any other number; the noun and an s when not given.
    """
    return f"{n:,} {noun if n == 1 else plural or noun + 's'}"
