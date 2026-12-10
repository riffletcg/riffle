"""Made-up prices of Magic's printings on the two days, in the shape each source serves.

Every source prices the Test Set's Lightning Bolt, which each knows by its own id. The
lists hold what makes prices hard to keep: a product TCGplayer renames between the days,
a price of zero, a source that gives one day and not the other, two sources that
disagree about one price, a vendor that lists one printing twice, a day that is the day
before on the vendor's own clock, a year's archive of past days, and in each list an id
no product has.
"""

import io
import json
import lzma
import zipfile
from datetime import datetime, timedelta

from tests.build.catalog import FIRST, SECOND, SOL_RING_ALPHA, listed, uid

BOLT = uid("printing/bolt/tst")
UNKNOWN = uid("printing/no such printing")
MTGO, MTGO_FOIL, MTGO_UNKNOWN = 41001, 41002, 49999


def tcgcsv_prices(day: datetime) -> bytes:
    """Write TCGplayer's prices of a group.

    They have a foil price of zero on the second day, and an unknown product.
    """
    first = day == FIRST
    rows = [
        {
            "productId": 500001,
            "subTypeName": "Normal",
            "marketPrice": 1.25 if first else 1.3,
            "lowPrice": 1.0,
        },
        {
            "productId": 500001,
            "subTypeName": "Foil",
            "marketPrice": 4.0 if first else 0,
        },
        {"productId": 500002, "subTypeName": "Normal", "marketPrice": 0.1},
    ]
    return listed(rows, "results", success=True, errors=[])


def tcgcsv_products() -> bytes:
    """Write the first day's products of the group, before TCGplayer renamed one."""
    return listed(
        [
            {
                "productId": 500001,
                "name": "Lightning Bolt (Test Set)",
                "categoryId": 1,
                "groupId": 100,
            }
        ],
        "results",
        success=True,
        errors=[],
    )


def cardmarket_guide() -> bytes:
    """Write Cardmarket's price guide of the second day; it gave none the first."""
    return listed(
        [
            {
                "idProduct": 600001,
                "idCategory": 1,
                "avg": 1.0,
                "trend": 1.1,
                "trend-foil": 3.5,
            },
            {"idProduct": 600002, "idCategory": 1, "trend": 0.05, "trend-foil": None},
        ],
        "priceGuides",
        version=1,
        createdAt="2026-12-02T02:45:12+0100",
    )


def cardkingdom(day: datetime) -> bytes:
    """Write Card Kingdom's price list.

    It has one printing listed twice, grades, a buy price, and unknown rows.
    """
    first = day == FIRST
    rows = [
        {
            "id": 1,
            "sku": "TST-010",
            "scryfall_id": BOLT,
            "is_foil": "false",
            "price_retail": "1.49",
            "qty_retail": 12,
            "price_buy": "0.60" if first else "0.65",
            "qty_buying": 20,
            "condition_values": {
                "nm_price": "1.49",
                "nm_qty": 8,
                "ex_price": "1.19",
                "ex_qty": 4,
            },
        },
        {
            "id": 2,
            "sku": "TST-010B",
            "scryfall_id": BOLT,
            "is_foil": "false",
            "price_retail": "1.79",
            "qty_retail": 3,
        },
        {
            "id": 3,
            "sku": "TST-010F",
            "scryfall_id": BOLT,
            "is_foil": "true",
            "price_retail": "5.99",
            "qty_retail": 1,
        },
        {
            "id": 4,
            "sku": "LEA-269",
            "scryfall_id": SOL_RING_ALPHA,
            "is_foil": "false",
            "price_retail": "2499.99",
            "qty_retail": 1,
            "price_buy": "1500.00",
            "qty_buying": 2,
        },
        {
            "id": 5,
            "sku": "XXX-001",
            "scryfall_id": UNKNOWN,
            "is_foil": "false",
            "price_retail": "0.25",
        },
        {"id": 6, "sku": "XXX-002", "is_foil": "false", "price_retail": "0.25"},
    ]
    return listed(rows, "data", meta={"created_at": f"{day:%Y-%m-%d} 19:00:00"})


def manapool() -> bytes:
    """Write Mana Pool's singles of the second day, in cents."""
    return listed(
        [
            {
                "scryfall_id": BOLT,
                "available_quantity": 9,
                "price_cents_nm": 135,
                "price_cents_nm_foil": 520,
                "price_cents_nm_etched": None,
            },
            {"scryfall_id": UNKNOWN, "price_cents_nm": 25},
        ],
        meta={"as_of": "2026-12-02T09:00:00Z"},
    )


def _zipped(files: dict[str, bytes]) -> bytes:
    """Zip files with one fixed time on each, so the same files make the same bytes."""
    held = io.BytesIO()
    with zipfile.ZipFile(held, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, body in files.items():
            archive.writestr(
                zipfile.ZipInfo(name, date_time=(2026, 12, 1, 0, 0, 0)),
                body,
                zipfile.ZIP_DEFLATED,
            )
    return held.getvalue()


def goatbots_day(day: datetime) -> bytes:
    """Write GoatBots' zip of one day's prices, in tickets, by Magic Online id."""
    prices = {
        str(MTGO): 0.05 if day == FIRST else 0.06,
        str(MTGO_FOIL): 0.2,
        str(MTGO_UNKNOWN): 1.5,
    }
    return _zipped({f"price-history-{day:%Y-%m-%d}.txt": json.dumps(prices).encode()})


def goatbots_year() -> bytes:
    """Write GoatBots' archive of the year so far: two days of November."""
    return _zipped(
        {
            f"price-history-2026-11-{day:02d}.txt": json.dumps(
                {str(MTGO): price}
            ).encode()
            for day, price in ((29, 0.04), (30, 0.05))
        }
    )


def goatbots_cards() -> bytes:
    """Write GoatBots' card definitions: the Bolt and its foil, under their own ids."""
    cards = {
        str(MTGO): {
            "name": "Lightning Bolt",
            "cardset": "TST",
            "rarity": "Common",
            "foil": 0,
        },
        str(MTGO_FOIL): {
            "name": "Lightning Bolt",
            "cardset": "TST",
            "rarity": "Common",
            "foil": 1,
        },
    }
    return _zipped({"card-definitions.txt": json.dumps(cards).encode()})


def mtgjson_today() -> bytes:
    """Write MTGJSON's prices of the second day, packed.

    They hold the vendors it carries, and one Riffle does not keep.
    """
    day = f"{SECOND:%Y-%m-%d}"
    bolt = {
        "paper": {
            "cardkingdom": {
                "retail": {"normal": {day: 1.49}, "foil": {day: 5.99}},
                "buylist": {"normal": {day: 0.65}},
                "currency": "USD",
            },
            "cardsphere": {"retail": {"normal": {day: 1.0}}, "currency": "USD"},
        },
        "mtgo": {"cardhoarder": {"retail": {"normal": {day: 0.05}}, "currency": "USD"}},
    }
    whole = {
        "meta": {"date": day, "version": "5.2.2+20261202"},
        "data": {uid("mtgjson/bolt/tst"): bolt},
    }
    return lzma.compress(json.dumps(whole).encode(), preset=6)


def captures() -> list[tuple[str, str, str, bytes, datetime]]:
    """Return every price capture of the two days.

    Each gives its source, feed, address, body, and its source's stamp.
    """
    group = "https://tcgcsv.com/tcgplayer/1/100"
    goatbots = "https://www.goatbots.com/download/prices"
    held = []
    for day in (FIRST, SECOND):
        held += [
            (
                "tcgcsv",
                "1/100/prices",
                f"{group}/prices",
                tcgcsv_prices(day),
                day.replace(hour=8),
            ),
            (
                "cardkingdom",
                "pricelist",
                "https://api.cardkingdom.com/api/v2/pricelist",
                cardkingdom(day),
                # Seven in the evening in Los Angeles, which is the next day in UTC.
                day.replace(hour=3) + timedelta(days=1),
            ),
            (
                "goatbots",
                "price-history",
                f"{goatbots}/price-history.zip",
                goatbots_day(day),
                day.replace(hour=0),
            ),
        ]
    early = SECOND.replace(hour=2, minute=45)
    return [
        *held,
        (
            "tcgcsv",
            "1/100/products",
            f"{group}/products",
            tcgcsv_products(),
            FIRST.replace(hour=8),
        ),
        (
            "cardmarket",
            "price-guide/1",
            "https://downloads.example/price_guide_1.json",
            cardmarket_guide(),
            early,
        ),
        (
            "manapool",
            "singles",
            "https://manapool.com/api/v1/prices/singles",
            manapool(),
            SECOND.replace(hour=9),
        ),
        (
            "goatbots",
            "price-history/2026",
            f"{goatbots}/price-history-2026.zip",
            goatbots_year(),
            FIRST.replace(hour=0),
        ),
        (
            "goatbots",
            "card-definitions",
            f"{goatbots}/card-definitions.zip",
            goatbots_cards(),
            FIRST.replace(hour=0),
        ),
        (
            "mtgjson",
            "AllPricesToday.json.xz",
            "https://mtgjson.com/api/v5/AllPricesToday.json.xz",
            mtgjson_today(),
            early,
        ),
    ]
