"""Test `riffle decks`: a line per deck note, narrowed by filters, sorted by any column.

Each column is as wide as its longest value.
"""

import pytest

from tests.cli.conftest import document, lines, write_decks
from tests.conftest import invoke

NOTE = """---
game: mtg
format: {fmt}
strategy: {strategy}
archetype: {archetype}
colors: {colors}
{checked}---

## Moxfield import

```
{cards}
```
"""


def _text(note: dict) -> str:
    checked = f"checked: {note['checked']}\n" if "checked" in note else ""
    return NOTE.format(
        fmt=note.get("format", "modern"),
        strategy=note.get("strategy", "aggro"),
        archetype=note.get("archetype", "burn"),
        colors=note.get("colors", "[R]"),
        checked=checked,
        cards=note["cards"],
    )


def _vault(mtg, *notes: dict) -> None:
    """The test config's vault holding these notes.

    Each is a dict: folder, slug, cards, and any of format, strategy, archetype, colors,
    checked.
    """
    write_decks(mtg, notes, _text)


def decks(*args: str, code: int = 0) -> list[str]:
    return lines("decks", *args, code=code)


AESI = {
    "folder": "commander",
    "slug": "simic-aesi-tyrant-of-gyre-strait-lands",
    "format": "commander",
    "strategy": "ramp",
    "archetype": "lands",
    "colors": "[G, U]",
    "checked": "2026-09-30",
    "cards": "1 Aesi, Tyrant of Gyre Strait\n99 Forest",
}
BURN = {"folder": "modern", "slug": "burn", "cards": "60 Mountain"}
TWIN = {
    "folder": "legacy",
    "slug": "twin",
    "format": "legacy",
    "strategy": "combo",
    "archetype": "[combo, tempo]",
    "colors": "[U, R]",
    "checked": "2026-10-01",
    "cards": "4 Sol Ring\n4 Cyclonic Rift\n52 Island",
}
WASTES = {
    "folder": "modern",
    "slug": "eldrazi",
    "strategy": "ramp",
    "colors": "[]",
    "cards": "60 Wastes",
}


def test_each_column_is_as_wide_as_its_longest_value_and_the_list_is_by_name(mtg):
    _vault(mtg, AESI, BURN)
    assert decks() == [
        "burn                                    modern     aggro  R    60 cards  not "
        "checked",
        "simic-aesi-tyrant-of-gyre-strait-lands  commander  ramp   GU  100 cards  "
        "checked 2026-09-30",
    ]


def test_with_json_each_deck_is_an_object_in_the_same_order(mtg):
    _vault(mtg, AESI, BURN)

    said = document("decks", "--sort", "cards")

    assert [each["deck"] for each in said] == [
        "burn",
        "simic-aesi-tyrant-of-gyre-strait-lands",
    ]
    assert said[1] == {
        "deck": "simic-aesi-tyrant-of-gyre-strait-lands",
        "format": "commander",
        "strategy": "ramp",
        "archetype": "lands",
        "checked": "2026-09-30",
        "colors": "GU",
        "cards": 100,
    }


def test_widths_count_terminal_cells_not_characters(mtg):
    decomposed = (
        "séance"  # "séance" as macOS can return it: an e, then a combining accent
    )
    _vault(
        mtg,
        {"folder": "modern", "slug": decomposed, "cards": "60 Island"},
        {
            "folder": "modern",
            "slug": "wide-象",
            "format": "legacy",
            "cards": "60 Island",
        },  # 象 takes two cells
    )
    assert decks() == [
        f"{decomposed}   modern  aggro  R  60 cards  not checked",
        "wide-象  legacy  aggro  R  60 cards  not checked",
    ]


def test_colorless_is_c_and_a_list_value_is_joined(mtg):
    _vault(mtg, WASTES, {**BURN, "format": "[legacy, vintage]"})
    assert decks() == [
        "burn     legacy, vintage  aggro  R  60 cards  not checked",
        "eldrazi  modern           ramp   C  60 cards  not checked",
    ]


def test_an_empty_vault_prints_nothing(mtg):
    _vault(mtg)
    assert decks() == []
    assert decks("--format", "modern") == []  # nothing to match isn't a typo


@pytest.mark.parametrize(
    ("args", "slugs"),
    [
        (["--format", "MODERN"], ["burn", "eldrazi"]),
        (["--strategy", "ramp"], ["eldrazi", "simic-aesi-tyrant-of-gyre-strait-lands"]),
        (
            ["--strategy", "ramp", "--format", "commander"],
            ["simic-aesi-tyrant-of-gyre-strait-lands"],
        ),
        (["--archetype", "tempo"], ["twin"]),  # any item of a list
        (
            ["--colors", "ug"],
            ["simic-aesi-tyrant-of-gyre-strait-lands"],
        ),  # any order, exactly these
        (["--colors", "u"], []),
        (["--colors", "c"], ["eldrazi"]),
    ],
)
def test_filters_narrow_the_list(mtg, args, slugs):
    _vault(mtg, AESI, BURN, TWIN, WASTES)
    lines = decks(*args, code=0 if slugs else 3)
    assert [
        line.split()[0] for line in lines if not line.startswith("no decks")
    ] == slugs


def test_filters_that_match_no_deck_together_say_so_and_exit_3(mtg):
    _vault(mtg, AESI, BURN)
    assert decks("--format", "modern", "--strategy", "ramp", code=3) == [
        "no decks match"
    ]


def test_a_value_no_deck_has_names_the_ones_there_are(mtg, plain):
    _vault(mtg, AESI, BURN)
    result = invoke("decks", "--format", "moden")
    assert result.exit_code == 2
    said = (
        "Invalid value for '--format': no deck has format moden; the vault has "
        "commander, modern"
    )
    assert said in plain(result.output)


def test_among_many_values_a_typo_gets_the_close_ones(mtg, plain):
    notes = [{**BURN, "slug": f"deck-{n}", "archetype": f"theme{n}"} for n in range(13)]
    _vault(mtg, *notes, {**BURN, "slug": "tribal", "archetype": "tribal"})
    result = invoke("decks", "--archetype", "tribel")
    assert result.exit_code == 2
    assert "no deck has archetype tribel; close: tribal" in plain(result.output)
    result = invoke("decks", "--archetype", "zzz")
    assert (
        "no deck has archetype zzz" in plain(result.output)
        and "close" not in result.output
    )


@pytest.mark.parametrize(
    ("args", "why"),
    [
        (["--colors", "wx"], "wubrg"),
        (["--sort", "price"], "'price' is not one of 'name'"),
    ],
)
def test_a_bad_color_or_sort_is_refused(mtg, plain, args, why):
    _vault(mtg, BURN)
    result = invoke("decks", *args)
    assert result.exit_code == 2 and why in plain(result.output)


@pytest.mark.parametrize(
    ("key", "slugs"),
    [
        (
            "cards",
            ["burn", "eldrazi", "twin", "simic-aesi-tyrant-of-gyre-strait-lands"],
        ),
        (
            "checked",
            ["burn", "eldrazi", "simic-aesi-tyrant-of-gyre-strait-lands", "twin"],
        ),
        (
            "colors",
            ["eldrazi", "simic-aesi-tyrant-of-gyre-strait-lands", "burn", "twin"],
        ),
        (
            "format",
            ["simic-aesi-tyrant-of-gyre-strait-lands", "twin", "burn", "eldrazi"],
        ),
        (
            "strategy",
            ["burn", "twin", "eldrazi", "simic-aesi-tyrant-of-gyre-strait-lands"],
        ),
    ],
)
def test_sort_by_a_column_then_by_name(mtg, key, slugs):
    _vault(mtg, AESI, BURN, TWIN, WASTES)
    assert [line.split()[0] for line in decks("--sort", key)] == slugs


def test_to_buy_reads_the_collection_and_keeps_decks_with_at_most_n_left(mtg, opened):
    """No collection: every card but the basics is to buy.

    Twin needs Sol Ring and Cyclonic Rift.
    """
    _vault(mtg, {**TWIN, "cards": "4 Sol Ring\n4 Cyclonic Rift\n52 Forest"}, AESI)
    assert decks("--to-buy", "1") == [
        "simic-aesi-tyrant-of-gyre-strait-lands  commander  ramp  GU  100 cards  "
        "checked 2026-09-30  1 to buy"
    ]
    assert [line.split()[0] for line in decks("--sort", "to-buy")] == [
        "simic-aesi-tyrant-of-gyre-strait-lands",
        "twin",
    ]
    assert decks("--to-buy", "0", code=3) == ["no decks match"]
    assert opened == ["open", "close"] * 3


def test_a_note_that_names_no_colors_shows_none(mtg):
    _vault(mtg, BURN)
    note = mtg / "modern" / "burn.md"
    note.write_text(note.read_text().replace("colors: [R]\n", ""))
    assert decks() == [
        "burn  modern  aggro    60 cards  not checked"
    ]  # an empty column keeps its place
