import json
from datetime import date

import pytest

from riffle import curation
from riffle.common import files
from riffle.common.errors import Unreadable

GAME = """
version = 1
code = "mtg"
name = "Magic: The Gathering"
components = ["card", "token"]
markets = ["paper", "mtgo"]
finishes = ["nonfoil", "foil"]
capabilities = ["identity"]
"""
FORMAT = """
schema = 1
game = "mtg"
format = "commander"
name = "Commander"
version = "1.0.0"
author = "riffle"
kind = "deck"
banned = "legalities"

[[sections]]
name = "commander"
min = 1
max = 2

[[sections]]
name = "main"
min = 1

[[limits]]
limit = "count"
min = 100
max = 100

[[limits]]
limit = "copies"
max = 1
where = "-t:basic"

[[requires]]
rule = "identity"
params = { section = "commander", field = "color_identity" }
"""
DIGEST = "ab" * 32


@pytest.fixture
def root(tmp_path):
    return tmp_path / "curation"


def put(root, name, text):
    path = root / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    return path


def refused(root, name, reader, *args):
    with pytest.raises(Unreadable) as error:
        reader(*args, root=root)
    assert error.value.path == root / name
    return error.value.why


def test_a_game_is_read_with_what_it_declares(root):
    put(
        root,
        "games/mtg.toml",
        GAME + 'creating_source = "scryfall"\n[seeds]\ncard = "scryfall_oracle"\n',
    )
    assert curation.games(root) == {
        "mtg": curation.Game(
            code="mtg",
            name="Magic: The Gathering",
            components=("card", "token"),
            markets=("paper", "mtgo"),
            finishes=("nonfoil", "foil"),
            capabilities=("identity",),
            creating_source="scryfall",
            seeds={"card": "scryfall_oracle"},
        )
    }


def test_a_game_whose_creating_source_is_not_chosen_names_none(root):
    put(root, "games/mtg.toml", GAME)
    game = curation.games(root)["mtg"]
    assert game.creating_source is None
    assert game.seeds == {}


def test_a_game_without_its_components_is_refused(root):
    put(root, "games/mtg.toml", GAME.replace('components = ["card", "token"]\n', ""))
    assert refused(root, "games/mtg.toml", curation.games) == "components is missing"


def test_a_game_filed_under_another_code_is_refused(root):
    put(root, "games/fab.toml", GAME)
    assert (
        refused(root, "games/fab.toml", curation.games)
        == "code is 'mtg', and the file is named for 'fab'"
    )


def test_living_legend_points_are_read_by_hero_with_the_day_and_the_page_they_came_from(
    root,
):
    page = "https://fabtcg.com/resources/rules-and-policy-center/living-legend/"
    put(
        root,
        "living_legend/fab.toml",
        f'version = 1\nsource = "{page}"\n'
        '[heroes."Dorinthea Ironsong"]\npoints = 12\nread = 2026-12-08\n',
    )

    assert curation.living_legend("fab", root=root) == {
        "Dorinthea Ironsong": curation.Legend(
            "Dorinthea Ironsong", 12, date(2026, 12, 8), page
        )
    }
    assert curation.living_legend("mtg", root=root) == {}
    put(
        root,
        "living_legend/fab.toml",
        f'version = 1\nsource = "{page}"\n[heroes.Dorinthea]\npoints = 40\n'
        'read = 2026-12-08\nyoung = true\nweapons = ["Dawnblade, Resplendent"]\n',
    )
    assert curation.living_legend("fab", root=root)["Dorinthea"] == curation.Legend(
        "Dorinthea", 40, date(2026, 12, 8), page, True, ("Dawnblade, Resplendent",)
    )
    put(
        root,
        "living_legend/fab.toml",
        f'version = 1\nsource = "{page}"\n[heroes.Kano]\npoints = 3\n',
    )
    assert "read" in refused(
        root, "living_legend/fab.toml", curation.living_legend, "fab"
    )


def test_a_format_is_read_with_its_deck_rules(root):
    put(root, "formats/mtg/commander.toml", FORMAT)
    commander = curation.formats("mtg", root)["commander"]
    assert commander.sections == (
        curation.Section("commander", min=1, max=2),
        curation.Section("main", min=1),
    )
    assert commander.limits == (
        curation.Limit("count", min=100, max=100),
        curation.Limit("copies", max=1, where="-t:basic"),
    )
    assert commander.requires == (
        curation.Requirement(
            "identity", {"section": "commander", "field": "color_identity"}
        ),
    )
    assert (commander.banned, commander.restricted) == ("legalities", ())
    assert (commander.kind, commander.markets, commander.pool) == (
        "deck",
        (),
        curation.Pool(),
    )


def test_a_format_gives_back_the_document_it_was_written_as(root):
    put(root, "formats/mtg/commander.toml", FORMAT)
    document = curation.formats("mtg", root)["commander"].document()
    assert json.loads(json.dumps(document)) == document
    assert document["schema"] == 1
    assert document["sections"][1] == {"name": "main", "min": 1, "counts": True}
    assert document["limits"] == [
        {"limit": "count", "min": 100, "max": 100},
        {"limit": "copies", "max": 1, "where": "-t:basic"},
    ]
    assert document["requires"] == [
        {
            "rule": "identity",
            "params": {"section": "commander", "field": "color_identity"},
        }
    ]
    assert "edition" not in document and "packs" not in document
    # A format with no pool of its own allows every item, so its document names none.
    assert "pool" not in document


def test_a_format_with_named_items_a_pool_and_packs_keeps_them(root):
    extra = (
        'restricted = ["sol-ring"]\n[pool]\nwhere = "f:vintage"\nadd = '
        '["a"]\n[packs]\nsheets = []\n'
    )
    put(
        root,
        "formats/mtg/cube.toml",
        FORMAT.replace("commander", "cube", 1).replace(
            "[[sections]]", extra + "[[sections]]", 1
        ),
    )
    cube = curation.formats("mtg", root)["cube"]
    assert cube.restricted == ("sol-ring",)
    assert cube.pool == curation.Pool(where="f:vintage", add=("a",))
    assert cube.packs == {"sheets": []}


def test_a_format_without_its_sections_is_refused(root):
    put(root, "formats/mtg/commander.toml", FORMAT.split("[[sections]]")[0])
    assert (
        refused(root, "formats/mtg/commander.toml", curation.formats, "mtg")
        == "sections is missing"
    )


def test_a_format_of_a_newer_schema_or_with_an_unknown_part_is_refused(root):
    path = put(
        root, "formats/mtg/commander.toml", FORMAT.replace("schema = 1", "schema = 2")
    )
    assert (
        refused(root, "formats/mtg/commander.toml", curation.formats, "mtg")
        == "schema is 2, not 1"
    )
    path.write_text(FORMAT.replace("max = 2", "most = 2"), encoding="utf-8")
    assert refused(root, "formats/mtg/commander.toml", curation.formats, "mtg") == (
        "sections[0].most is not a key this file may have"
    )


def test_a_format_filed_under_another_game_or_name_is_refused(root):
    put(root, "formats/fab/commander.toml", FORMAT)
    assert refused(root, "formats/fab/commander.toml", curation.formats, "fab") == (
        "game is 'mtg', and the folder is 'fab'"
    )
    put(root, "formats/mtg/edh.toml", FORMAT)
    assert refused(root, "formats/mtg/edh.toml", curation.formats, "mtg") == (
        "format is 'commander', and the file is named for 'edh'"
    )


def test_a_game_with_no_formats_has_none(root):
    root.mkdir()
    assert curation.formats("fab", root) == {}


def test_a_format_keeps_its_other_names_and_the_markets_it_is_played_in(root):
    put(
        root,
        "formats/mtg/commander.toml",
        FORMAT.replace(
            "[[sections]]",
            'markets = ["paper", "mtgo"]\naliases = ["edh", "cmdr"]\n[[sections]]',
            1,
        ),
    )
    commander = curation.formats("mtg", root)["commander"]
    assert (commander.markets, commander.aliases) == (
        ("paper", "mtgo"),
        ("edh", "cmdr"),
    )
    # Another name is no part of the definition the list evaluator reads.
    document = commander.document()
    assert (document["markets"], "aliases" in document) == (["paper", "mtgo"], False)


def test_a_legality_change_names_its_item_and_carries_its_announcement(root):
    change = (
        '[[changes]]\nformat = "modern"\nid = "0001"\nstatus = "banned"\n'
        'announced = 2019-01-21\nurl = "https://example.org/a"\n'
    )
    put(
        root, "legality/mtg.toml", "version = 1\n" + change + "effective = 2019-01-25\n"
    )
    assert curation.legality("mtg", root) == (
        {
            "format": "modern",
            "id": "0001",
            "status": "banned",
            "announced": date(2019, 1, 21),
            "url": "https://example.org/a",
            "effective": date(2019, 1, 25),
        },
    )
    assert curation.legality("fab", root) == ()
    put(root, "legality/mtg.toml", "version = 1\n" + change)
    assert "effective" not in curation.legality("mtg", root)[0]


@pytest.mark.parametrize(
    ("line", "why"),
    [
        ('url = "https://example.org/a"\n', "changes[0].url is missing"),
        ('id = "0001"\n', "changes[0].id is missing"),
    ],
)
def test_a_legality_change_without_its_item_or_its_announcement_is_refused(
    root, line, why
):
    change = (
        '[[changes]]\nformat = "modern"\nid = "0001"\nstatus = "banned"\n'
        'announced = 2019-01-21\nurl = "https://example.org/a"\n'
    )
    put(root, "legality/mtg.toml", "version = 1\n" + change.replace(line, ""))
    assert refused(root, "legality/mtg.toml", curation.legality, "mtg") == why


def test_a_legality_change_to_a_status_no_card_has_is_refused(root):
    change = (
        '[[changes]]\nformat = "modern"\nid = "0001"\nstatus = "suspended"\n'
        'announced = 2019-01-21\nurl = "https://example.org/a"\n'
    )
    put(root, "legality/mtg.toml", "version = 1\n" + change)
    assert "changes[0].status is 'suspended'" in refused(
        root, "legality/mtg.toml", curation.legality, "mtg"
    )


def test_currencies_and_vendors_are_read_by_code(root):
    put(
        root,
        "currencies.toml",
        'version = 1\n[currencies.TIX]\nname = "Event ticket"\nkind = "in_game"\ngame '
        '= "mtg"\n'
        '[currencies.USD]\nname = "Dollar"\nkind = "money"\n',
    )
    put(
        root,
        "vendors.toml",
        'version = 1\n[vendors.goatbots]\nname = "GoatBots"\nmarket = "mtgo"\ncurrency '
        '= "TIX"\n'
        'sources = ["goatbots"]\n',
    )
    assert curation.currencies(root) == {
        "TIX": curation.Currency("TIX", "Event ticket", "in_game", "mtg"),
        "USD": curation.Currency("USD", "Dollar", "money"),
    }
    assert curation.vendors(root) == {
        "goatbots": curation.Vendor(
            "goatbots", "GoatBots", "mtgo", "TIX", ("goatbots",)
        )
    }


def test_a_currency_of_an_unknown_kind_is_refused(root):
    put(
        root,
        "currencies.toml",
        'version = 1\n[currencies.PTS]\nname = "Points"\nkind = "points"\n',
    )
    assert refused(root, "currencies.toml", curation.currencies) == (
        "currencies.PTS.kind is 'points', not 'money' or 'in_game' or 'crafting'"
    )


def test_the_single_files_are_required(root):
    root.mkdir()
    assert refused(root, "currencies.toml", curation.currencies) == "is missing"
    assert refused(root, "vendors.toml", curation.vendors) == "is missing"
    assert refused(root, "quality.toml", curation.quality) == "is missing"


def test_aliases_map_a_renamed_id_to_the_first_and_an_absent_file_has_none(root):
    put(
        root,
        "aliases/scryfall_oracle.toml",
        'version = 1\n[aliases]\n"new" = "first"\n"newer" = "first"\n',
    )
    assert curation.aliases("scryfall_oracle", root) == {
        "new": "first",
        "newer": "first",
    }
    assert curation.aliases("scryfall_set", root) == {}
    put(root, "aliases/scryfall.toml", "version = 1\n[aliases]\n")
    assert curation.aliases("scryfall", root) == {}


def test_an_alias_that_points_at_another_alias_is_refused(root):
    put(root, "aliases/scryfall.toml", 'version = 1\n[aliases]\n"b" = "a"\n"c" = "b"\n')
    assert refused(root, "aliases/scryfall.toml", curation.aliases, "scryfall") == (
        "c point at other aliases; point them at the first id"
    )


def test_merges_map_a_row_a_source_folded_away_to_the_row_that_is_kept(root):
    put(
        root,
        "aliases/scryfall_oracle.toml",
        'version = 1\n[aliases]\n"new" = "first"\n[merges]\n"twin" = "kept"\n"other" = '
        '"kept"\n',
    )
    assert curation.merges("scryfall_oracle", root) == {"twin": "kept", "other": "kept"}
    assert curation.aliases("scryfall_oracle", root) == {"new": "first"}
    assert curation.merges("scryfall_set", root) == {}


def test_a_merge_that_points_at_a_row_merged_away_itself_is_refused(root):
    put(root, "aliases/scryfall.toml", 'version = 1\n[merges]\n"b" = "a"\n"c" = "b"\n')
    assert refused(root, "aliases/scryfall.toml", curation.merges, "scryfall") == (
        "c point at merged ids; point them at the row that is kept"
    )


def test_an_alias_that_is_not_an_id_is_refused(root):
    put(root, "aliases/scryfall.toml", 'version = 1\n[aliases]\n"b" = 7\n')
    assert refused(root, "aliases/scryfall.toml", curation.aliases, "scryfall") == (
        "aliases.b should be text, and is 7"
    )


def test_a_correction_carries_a_reason_and_a_date(root):
    row = (
        '[[corrections]]\nsource = "tcgcsv"\nexternal_id = "1"\nreason = "two '
        'matched"\ndate = 2026-11-30\n'
    )
    put(root, "corrections/external_ids.toml", "version = 1\n" + row)
    assert curation.corrections("external_ids", root) == (
        {
            "source": "tcgcsv",
            "external_id": "1",
            "reason": "two matched",
            "date": date(2026, 11, 30),
        },
    )
    assert curation.corrections("prices", root) == ()
    put(
        root,
        "corrections/external_ids.toml",
        "version = 1\n" + row.replace("date = 2026-11-30\n", ""),
    )
    assert refused(
        root, "corrections/external_ids.toml", curation.corrections, "external_ids"
    ) == ("corrections[0].date is missing")
    put(
        root,
        "corrections/external_ids.toml",
        "version = 1\n" + row.replace("2026-11-30", '"today"'),
    )
    assert refused(
        root, "corrections/external_ids.toml", curation.corrections, "external_ids"
    ) == ("corrections[0].date should be a date, and is 'today'")


def exclusion(**changed):
    row = {
        "feed": '"bulk/default_cards"',
        "stamp": '"2026-10-05T09:00:00Z"',
        "sha256": f'"{DIGEST}"',
        "reason": '"the download was cut short"',
        "date": "2026-10-06",
        **changed,
    }
    lines = "".join(
        f"{key} = {value}\n" for key, value in row.items() if value is not None
    )
    return "version = 1\n[[exclusions]]\n" + lines


def test_an_exclusion_names_one_capture_by_its_identity(root):
    put(root, "exclusions/scryfall.toml", exclusion())
    assert curation.exclusions("scryfall", root) == (
        curation.Exclusion(
            source="scryfall",
            feed="bulk/default_cards",
            stamp="2026-10-05T09:00:00Z",
            sha256=DIGEST,
            reason="the download was cut short",
            date=date(2026, 10, 6),
        ),
    )
    assert curation.exclusions("tcgcsv", root) == ()


@pytest.mark.parametrize(
    ("changed", "why"),
    [
        ({"reason": None}, "exclusions[0].reason is missing"),
        ({"date": None}, "exclusions[0].date is missing"),
        ({"sha256": '"abc"'}, "exclusions[0].sha256 is not a SHA-256 digest: 'abc'"),
        ({"note": '"x"'}, "exclusions[0].note is not a key this file may have"),
    ],
)
def test_an_exclusion_without_a_reason_a_date_or_a_whole_digest_is_refused(
    root, changed, why
):
    put(root, "exclusions/scryfall.toml", exclusion(**changed))
    assert (
        refused(root, "exclusions/scryfall.toml", curation.exclusions, "scryfall")
        == why
    )


SOURCE = (
    'name = "scryfall"\nstore = "captures"\nhosts = '
    '["api.scryfall.com"]\n[pace]\nrequests = 10\n'
)


def test_each_source_s_table_is_handed_over_as_written_by_its_name(root):
    put(
        root,
        "sources/scryfall.toml",
        "version = 1\n" + SOURCE + '[[feeds]]\nname = "bulk"\n',
    )
    put(root, "sources/tcgcsv.toml", SOURCE.replace("scryfall", "tcgcsv"))
    found = curation.sources(root)
    assert list(found) == ["scryfall", "tcgcsv"]
    assert found["scryfall"] == {
        "name": "scryfall",
        "store": "captures",
        "hosts": ["api.scryfall.com"],
        "pace": {"requests": 10},
        "feeds": [{"name": "bulk"}],
    }


def test_a_source_without_a_required_key_or_under_another_name_is_refused(root):
    path = put(
        root, "sources/scryfall.toml", SOURCE.replace("[pace]\nrequests = 10\n", "")
    )
    assert refused(root, "sources/scryfall.toml", curation.sources) == "pace is missing"
    path.write_text(
        SOURCE.replace('name = "scryfall"', 'name = "mtgjson"'), encoding="utf-8"
    )
    assert refused(root, "sources/scryfall.toml", curation.sources) == (
        "name is 'mtgjson', and the file is named for 'scryfall'"
    )


def test_a_profile_page_without_a_handle_slot_is_refused(root):
    page = (
        'title = "Example"\ngames = ["mtg", "fab"]\n'
        'profile_url = "https://example.com/{handle}"\n[pace]'
    )
    put(root, "sources/scryfall.toml", SOURCE.replace("[pace]", page))
    found = curation.sources(root)["scryfall"]
    assert found["profile_url"] == "https://example.com/{handle}"
    assert (found["title"], found["games"]) == ("Example", ["mtg", "fab"])
    put(
        root,
        "sources/scryfall.toml",
        SOURCE.replace("[pace]", page.replace("{handle}", "players")),
    )
    assert "profile_url should be an https address with {handle} in it" in refused(
        root, "sources/scryfall.toml", curation.sources
    )


def test_a_profile_page_without_the_title_and_games_a_picker_shows_is_refused(root):
    page = 'profile_url = "https://example.com/{handle}"\n'
    for kept in ('title = "Example"\n', 'games = ["mtg"]\n', "games = []\n"):
        put(
            root,
            "sources/scryfall.toml",
            SOURCE.replace("[pace]", page + kept + "[pace]"),
        )
        assert refused(root, "sources/scryfall.toml", curation.sources) == (
            "a source with a profile_url needs a title and games"
        )


def test_the_register_is_read_from_the_data_directory_s_private_curation(
    tmp_path, monkeypatch
):
    monkeypatch.setenv(files.DATA_ENV, str(tmp_path))
    assert curation.register() == {}
    put(
        tmp_path,
        "private-curation/register/scryfall.toml",
        'source = "scryfall"\nredistribute = "yes"\n',
    )
    assert curation.register() == {
        "scryfall": {"source": "scryfall", "redistribute": "yes"}
    }
    assert curation.register(tmp_path / "private-curation") == curation.register()


def test_a_publisher_s_row_is_not_read_as_a_source_s(tmp_path):
    put(tmp_path, "register/scryfall.toml", 'source = "scryfall"\n')
    put(tmp_path, "register/publishers/wizards.toml", 'publisher = "wizards"\n')
    assert list(curation.register(tmp_path)) == ["scryfall"]


def test_a_register_row_filed_under_another_source_is_refused(tmp_path):
    put(tmp_path, "register/scryfall.toml", 'source = "mtgjson"\n')
    with pytest.raises(Unreadable, match=r"scryfall\.toml: source is 'mtgjson'"):
        curation.register(tmp_path)


QUALITY = """
version = 1
[gates.catalog_rows_lost]
dimension = "completeness"
level = "hold"
threshold = 0.02
[gates.feed_stale]
dimension = "timeliness"
level = "warn"
[cells]
min_contributors = 10
max_share = 0.5
"""


def test_the_quality_gates_and_the_limits_on_a_cell_are_read(root):
    put(root, "quality.toml", QUALITY)
    assert curation.quality(root) == curation.Quality(
        gates={
            "catalog_rows_lost": curation.Gate(
                "catalog_rows_lost", "completeness", "hold", 0.02
            ),
            "feed_stale": curation.Gate("feed_stale", "timeliness", "warn"),
        },
        min_contributors=10,
        max_share=0.5,
    )


@pytest.mark.parametrize(
    ("basis", "contributors", "top_share", "before", "published"),
    [
        ("consented", 10, 0.5, None, True),
        ("consented", 9, 0.1, None, False),
        ("consented", 20, 0.6, None, False),
        ("consented", 20, 0.1, 20, True),
        ("consented", 20, 0.1, 15, False),
        ("consented", 25, 0.1, 15, True),
        ("published", 1, 1.0, None, True),
    ],
)
def test_a_cell_of_consented_rows_is_published_only_within_the_limits(
    root, basis, contributors, top_share, before, published
):
    put(root, "quality.toml", QUALITY)

    limits = curation.quality(root)

    assert limits.publishable(basis, contributors, top_share, before) is published


def test_the_items_a_build_must_hold_are_read_with_the_set_and_number_each_is_known_by(
    root,
):
    known = (
        '[[known]]\ngame = "mtg"\nname = "Black Lotus"\nset = "lea"\nnumber = "232"\n'
        '[[known]]\ngame = "mtg"\nname = "Sol Ring"\nset = "lea"\n'
    )
    put(root, "quality.toml", QUALITY + known)
    assert curation.quality(root).known == (
        curation.Known("mtg", "Black Lotus", "lea", "232"),
        curation.Known("mtg", "Sol Ring", "lea"),
    )
    put(root, "quality.toml", QUALITY + '[[known]]\ngame = "mtg"\nname = "Sol Ring"\n')
    assert refused(root, "quality.toml", curation.quality) == "known[0].set is missing"


def test_a_gate_at_an_unknown_level_and_a_file_without_the_cell_limits_are_refused(
    root,
):
    put(root, "quality.toml", QUALITY.replace('"warn"', '"note"'))
    assert refused(root, "quality.toml", curation.quality) == (
        "gates.feed_stale.level is 'note', not 'warn' or 'hold'"
    )
    put(root, "quality.toml", QUALITY.split("[cells]")[0])
    assert refused(root, "quality.toml", curation.quality) == "cells is missing"


def test_a_dataset_s_description_is_read_by_dataset(root):
    described = (
        'version = 1\ntitle = "Catalog"\nsummary = "Every item."\nkeywords = '
        '["cards"]\n'
        'licence = "CC-BY-4.0"\ncadence = "daily"\ncontact = "data@example.org"\n'
        '[[creators]]\nname = "A Person"\n'
    )
    put(root, "datasets/catalog.toml", described)
    assert curation.datasets(root)["catalog"]["creators"] == [{"name": "A Person"}]
    assert "version" not in curation.datasets(root)["catalog"]
    put(root, "datasets/catalog.toml", described.replace('licence = "CC-BY-4.0"\n', ""))
    assert (
        refused(root, "datasets/catalog.toml", curation.datasets)
        == "licence is missing"
    )


def test_a_game_s_tags_and_archetype_rules_are_read_and_absent_files_give_none(root):
    put(
        root,
        "tags/mtg.toml",
        'version = 1\n[tags.ramp]\nkind = "item"\nname = "Ramp"\n',
    )
    put(root, "archetypes/mtg.toml", 'version = 1\n[[rules]]\narchetype = "Burn"\n')
    assert curation.tags("mtg", root) == {"ramp": {"kind": "item", "name": "Ramp"}}
    assert curation.archetypes("mtg", root) == {"rules": [{"archetype": "Burn"}]}
    assert curation.tags("fab", root) == {}
    assert curation.archetypes("fab", root) == {}
    put(
        root,
        "tags/mtg.toml",
        'version = 1\n[tags.ramp]\nkind = "card"\nname = "Ramp"\n',
    )
    assert (
        refused(root, "tags/mtg.toml", curation.tags, "mtg")
        == "tags.ramp.kind is 'card', not 'item' or 'art'"
    )


@pytest.mark.parametrize(
    "reader",
    [
        curation.games,
        curation.currencies,
        curation.vendors,
        curation.sources,
        curation.quality,
        curation.datasets,
        lambda root: curation.formats("mtg", root),
        lambda root: curation.aliases("scryfall", root),
        lambda root: curation.exclusions("scryfall", root),
    ],
)
def test_no_reader_reads_a_curation_folder_that_is_not_there(root, reader):
    with pytest.raises(Unreadable, match="the curation folder is missing"):
        reader(root)
