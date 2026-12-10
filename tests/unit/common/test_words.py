import pytest

from riffle.common.words import count


@pytest.mark.parametrize(
    ("n", "noun", "plural", "said"),
    [
        (1, "list", None, "1 list"),
        (0, "list", None, "0 lists"),
        (1204, "row", None, "1,204 rows"),
        (1, "copy", "copies", "1 copy"),
        (2, "copy", "copies", "2 copies"),
    ],
)
def test_a_count_says_its_noun_plural_unless_it_is_one(n, noun, plural, said):
    assert count(n, noun, plural) == said
