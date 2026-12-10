from riffle.common.colours import in_order


def test_colours_are_put_in_wubrg_order_never_the_alphabets():
    assert in_order(["G", "B", "U"]) == ["U", "B", "G"]


def test_a_symbol_that_is_not_a_colour_follows_the_colours_as_given():
    assert in_order(["C", "R", "W"]) == ["W", "R", "C"]
