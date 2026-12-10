"""Magic's market from each price source's two days: what each hard price becomes."""

from datetime import date
from decimal import Decimal

from riffle import build, curation
from riffle.build import identity
from tests.build import catalog, prices
from tests.build.support import golden, printing, table

BOLT = printing("bolt/tst")
SOL_RING = identity.derive("scryfall", catalog.SOL_RING_ALPHA)
FIRST, SECOND = date(2026, 12, 1), date(2026, 12, 2)


def priced(**having) -> list[dict]:
    """Return the price rows that have the values given, oldest first."""
    root, _made = golden()
    return sorted(
        table(root, "market", "prices", **having),
        key=lambda row: (row["date"], row["price"]),
    )


def days(**having) -> list[date]:
    return sorted({row["date"] for row in priced(**having)})


def test_a_product_its_source_renamed_keeps_its_prices_on_both_days():
    found = priced(source="tcgcsv", product_id=BOLT, finish="nonfoil")

    assert [(row["date"], row["price"]) for row in found] == [
        (FIRST, Decimal("1.25")),
        (SECOND, Decimal("1.3")),
    ]


def test_a_price_of_zero_is_left_out_and_the_day_before_stays():
    found = priced(source="tcgcsv", product_id=BOLT, finish="foil")

    assert [(row["date"], row["price"]) for row in found] == [(FIRST, Decimal(4))]


def test_a_source_that_gave_no_prices_on_a_day_has_no_row_for_that_day():
    assert days(source="cardmarket") == [SECOND]


def test_two_sources_that_disagree_about_one_price_each_keep_their_own():
    found = {
        row["source"]: row["price"]
        for row in priced(
            vendor="tcgplayer", product_id=BOLT, finish="nonfoil", date=SECOND
        )
    }

    assert found == {"tcgcsv": Decimal("1.3"), "scryfall": Decimal("1.2")}


def test_a_price_is_dated_by_the_day_on_its_sources_own_clock():
    stamps = sorted(
        {
            stamp
            for source, _feed, _url, _body, stamp in prices.captures()
            if source == "cardkingdom"
        }
    )

    assert [stamp.date() for stamp in stamps] == [date(2026, 12, 2), date(2026, 12, 3)]
    assert days(source="cardkingdom") == [FIRST, SECOND]


def test_a_years_archive_gives_the_days_before_the_first_capture():
    assert days(source="goatbots", finish="nonfoil") == [
        date(2026, 11, 29),
        date(2026, 11, 30),
        FIRST,
        SECOND,
    ]


def test_a_vendor_that_lists_one_printing_twice_gives_its_lowest_price_and_every_copy():
    (found,) = priced(
        source="cardkingdom",
        product_id=BOLT,
        finish="nonfoil",
        condition="NM",
        kind="sell",
        date=SECOND,
    )

    assert (found["price"], found["qty"]) == (Decimal("1.49"), 11)


def test_buy_and_sell_prices_are_kept_apart():
    found = {
        row["kind"]: row["price"]
        for row in priced(
            source="cardkingdom",
            product_id=BOLT,
            finish="nonfoil",
            condition="NM",
            date=FIRST,
        )
    }

    assert found == {"sell": Decimal("1.49"), "buy": Decimal("0.6")}


def test_each_price_keeps_its_vendors_currency_and_none_is_converted():
    vendors = {
        row["vendor"]: row["currency"]
        for row in table(golden()[0], "market", "vendors")
    }

    assert {row["currency"] for row in priced(vendor="cardmarket")} == {"EUR"}
    assert {row["currency"] for row in priced(vendor="goatbots")} == {"TIX"}
    assert all(row["currency"] == vendors[row["vendor"]] for row in priced())
    assert table(golden()[0], "market", "rates") == []


def test_magic_onlines_prices_are_their_own_market():
    vendors = {
        row["vendor"]: row["market"] for row in table(golden()[0], "market", "vendors")
    }

    assert {vendors[row["vendor"]] for row in priced(source="goatbots")} == {"mtgo"}
    assert vendors["tcgplayer"] == "paper"


def test_a_vendor_mtgjson_carries_that_curation_does_not_keep_is_left_out():
    assert {row["vendor"] for row in priced(source="mtgjson")} == {
        "cardkingdom",
        "cardhoarder",
    }


def test_ids_match_through_the_external_ids_and_those_no_product_has_are_counted():
    root, made = golden()
    counted = {
        row["source"]: row for row in build.manifest(made.id, root=root)["matching"]
    }

    assert {row["product_id"] for row in priced()} == {BOLT, SOL_RING}
    assert (
        counted["tcgcsv prices"]["matched"],
        counted["tcgcsv prices"]["unmatched"],
    ) == (1, 1)
    assert (
        counted["cardkingdom prices"]["matched"],
        counted["cardkingdom prices"]["unmatched"],
    ) == (2, 1)
    assert (
        counted["goatbots prices"]["matched"],
        counted["goatbots prices"]["unmatched"],
    ) == (2, 1)


def test_every_price_names_its_source_so_a_release_can_leave_out_one_kept_internal():
    defined = curation.sources()

    assert {row["source"] for row in priced()} <= set(defined)
    assert {
        name for name, source in defined.items() if source.get("internal_only")
    } >= {
        "cardkingdom",
        "manapool",
    }


def test_vendors_currencies_and_condition_scales_come_from_curation():
    root, _made = golden()

    assert {row["vendor"] for row in table(root, "market", "vendors")} == set(
        curation.vendors()
    )
    assert {row["currency"] for row in table(root, "market", "currencies")} == set(
        curation.currencies()
    )
    scales = {
        (row["scale"], row["grade"])
        for row in table(root, "market", "condition_scales")
    }
    assert scales == {
        (grade.scale, grade.grade) for grade in curation.conditions().grades
    }
