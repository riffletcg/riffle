"""Made-up captures of Magic's sources on two days.

They are small enough to read and wide enough to be hard.

The catalog's sources are written here; the price lists, the event pages, and the
owner's own files are written in ``prices``, ``events``, and ``owner`` beside it, from
the same names and ids, and kept in the same store.

Every payload here is written by hand in the shape its source serves. The cards cover
what makes a catalog hard to build: each kind of card with two sides or two halves,
tokens, an emblem, and an art card, a card printed in several sets, languages, and
finishes, a card that exists only on Arena, a banned and a restricted card, and a set
that is part of another. Between the first day and the second a card is renamed, a card
is banned, two records of one printing are folded together, a printing's id at its
source changes, one card's record is split in two, a printing is withdrawn, and a
printing is added.

Two basic lands, a dual land, and four blue spells give a real blue and red list a mana
base and a curve to score.

Three ids are real, the ones the pinned id vectors are derived from: Sol Ring, its Alpha
printing, and Alpha itself. Every other id is derived from a name, so it reads the same
in every test.
"""

import json
import lzma
import shutil
import uuid
from datetime import UTC, datetime, timedelta
from pathlib import Path

from riffle.captures import places
from riffle.captures.writing import COLLECTOR, OWNER, Writer
from riffle.common import files
from riffle.sources.contract import Stamp
from tests.providers.support import defined
from tests.unit.captures.support import fetched

FIRST = datetime(2026, 12, 1, 10, 5, tzinfo=UTC)
SECOND = FIRST + timedelta(days=1)
DAYS = (FIRST, SECOND)

SOL_RING = "6ad8011d-3471-4369-9d68-b264cc027487"
SOL_RING_ALPHA = "c4300d24-1cae-4dd5-be7e-38cc677cf5bd"
ALPHA = "288bd996-960e-448b-a187-9504c1930c2c"

# The last is a format the source gives statuses in and curation does not define.
FORMATS = (
    "standard",
    "pioneer",
    "modern",
    "legacy",
    "vintage",
    "pauper",
    "commander",
    "historic",
    "penny",
    "tinyleaders",
)


def uid(name: str) -> str:
    """Return the made-up id of a named thing."""
    return str(uuid.uuid5(uuid.NAMESPACE_DNS, f"{name}.fixture.riffle.test"))


SETS = {
    "lea": ("Limited Edition Alpha", "core", "1993-08-05", None),
    "ced": ("Collectors' Edition", "memorabilia", "1993-12-10", None),
    "sld": ("Secret Lair Drop", "box", "2019-12-02", None),
    "tst": ("Test Set", "expansion", "2026-01-16", None),
    "ttst": ("Test Set Tokens", "token", "2026-01-16", "tst"),
    "atst": ("Test Set Art Series", "memorabilia", "2026-01-16", "tst"),
    "ptst": ("Test Set Promos", "promo", "2026-01-16", "tst"),
    "ana": ("Arena New Player Experience", "starter", "2018-07-14", None),
}


def set_id(code: str) -> str:
    return ALPHA if code == "lea" else uid(f"set/{code}")


def legal(**said: str) -> dict[str, str]:
    """Return a status for every format: as said for those named, else not legal."""
    return dict.fromkeys(FORMATS, "not_legal") | said


EVERYWHERE = legal(**dict.fromkeys(FORMATS, "legal"))
NOWHERE = legal()
ETERNAL = legal(legacy="legal", vintage="legal", commander="legal")


def face(name: str, type_line: str, text: str, cost: str | None = None, **more) -> dict:
    """Write one side of a card."""
    said = {
        "object": "card_face",
        "name": name,
        "type_line": type_line,
        "oracle_text": text,
    }
    return said | ({"mana_cost": cost} if cost is not None else {}) | more


def card(name: str, code: str, number: str, key: str | None = None, **more) -> dict:
    """Write one printing as Scryfall's bulk file gives it.

    The ``key`` names its id where the name cannot.
    """
    title, kind, released, _parent = SETS[code]
    lang = more.get("lang", "en")
    said = {
        "object": "card",
        "id": uid(f"printing/{key or f'{name}/{code}/{number}/{lang}'}"),
        "oracle_id": uid(f"oracle/{name}"),
        "name": name,
        "lang": "en",
        "released_at": released,
        "layout": "normal",
        "cmc": 0.0,
        "color_identity": [],
        "keywords": [],
        "legalities": NOWHERE,
        "games": ["paper"],
        "finishes": ["nonfoil"],
        "promo": False,
        "digital": False,
        "set_id": set_id(code),
        "set": code,
        "set_name": title,
        "set_type": kind,
        "collector_number": number,
        "rarity": "common",
        "border_color": "black",
        "frame": "2015",
        "image_uris": {"normal": f"https://cards.example/{code}/{number}.jpg"},
    }
    return {name: value for name, value in (said | more).items() if value is not None}


BOLT = {
    "mana_cost": "{R}",
    "cmc": 1.0,
    "type_line": "Instant",
    "oracle_text": "Lightning Bolt deals 3 damage to any target.",
    "colors": ["R"],
    "color_identity": ["R"],
    "legalities": legal(
        modern="legal",
        legacy="legal",
        vintage="legal",
        pauper="legal",
        commander="legal",
    ),
    "artist": "Christopher Rush",
    "illustration_id": uid("art/bolt"),
}
LOTUS = {
    "mana_cost": "{0}",
    "type_line": "Artifact",
    "oracle_text": "{T}, Sacrifice Black Lotus: Add three mana of any one color.",
    "colors": [],
    "produced_mana": ["B", "G", "R", "U", "W"],
    "rarity": "rare",
    "artist": "Christopher Rush",
    "illustration_id": uid("art/lotus"),
}
RING = {
    "oracle_id": SOL_RING,
    "mana_cost": "{1}",
    "cmc": 1.0,
    "type_line": "Artifact",
    "oracle_text": "{T}: Add {C}{C}.",
    "colors": [],
    "produced_mana": ["C"],
    "rarity": "uncommon",
    "legalities": legal(legacy="banned", vintage="restricted", commander="legal"),
}
GOBLIN = {
    "layout": "token",
    "type_line": "Token Creature — Goblin",
    "oracle_text": "",
    "colors": ["R"],
    "color_identity": ["R"],
    "power": "1",
    "toughness": "1",
    "artist": "Dave Kendall",
}
PRICES = {
    "usd": "1.20",
    "usd_foil": "4.10",
    "usd_etched": None,
    "eur": "1.05",
    "eur_foil": None,
    "tix": "0.04",
}
"""Scryfall's prices of the Test Set's Bolt, the same both days."""
MELD = [
    {
        "object": "related_card",
        "id": uid("printing/gisela"),
        "component": "meld_part",
        "name": "Gisela",
    },
    {
        "object": "related_card",
        "id": uid("printing/bruna"),
        "component": "meld_part",
        "name": "Bruna",
    },
    {
        "object": "related_card",
        "id": uid("printing/brisela"),
        "component": "meld_result",
        "name": "Brisela",
    },
]


def _lands_and_spells() -> list[dict]:
    """Return the lands and blue spells a blue and red list is built from."""
    basic = {"colors": [], "legalities": EVERYWHERE}
    blue = {"cmc": 1.0, "colors": ["U"], "color_identity": ["U"], "legalities": ETERNAL}
    return [
        card(
            "Island",
            "lea",
            "289",
            type_line="Basic Land — Island",
            oracle_text="({T}: Add {U}.)",
            produced_mana=["U"],
            color_identity=["U"],
            **basic,
        ),
        card(
            "Mountain",
            "lea",
            "292",
            type_line="Basic Land — Mountain",
            oracle_text="({T}: Add {R}.)",
            produced_mana=["R"],
            color_identity=["R"],
            **basic,
        ),
        card(
            "Volcanic Island",
            "lea",
            "286",
            type_line="Land — Island Mountain",
            oracle_text="({T}: Add {U} or {R}.)",
            colors=[],
            color_identity=["R", "U"],
            produced_mana=["R", "U"],
            legalities=ETERNAL,
            rarity="rare",
        ),
        card(
            "Counterspell",
            "lea",
            "54",
            mana_cost="{U}{U}",
            type_line="Instant",
            oracle_text="Counter target spell.",
            **blue | {"cmc": 2.0},
        ),
        card(
            "Brainstorm",
            "tst",
            "11",
            mana_cost="{U}",
            type_line="Instant",
            oracle_text="Draw three cards, then put two cards from your hand on top "
            "of your library in any order.",
            **blue,
        ),
        card(
            "Ponder",
            "tst",
            "12",
            mana_cost="{U}",
            type_line="Sorcery",
            oracle_text="Look at the top three cards of your library, then you may "
            "shuffle. Draw a card.",
            **blue,
        ),
        card(
            "Preordain",
            "tst",
            "13",
            mana_cost="{U}",
            type_line="Sorcery",
            oracle_text="Scry 2, then draw a card.",
            **blue,
        ),
    ]


def _both_days() -> list[dict]:
    """Return the printings both days hold unchanged."""
    return [
        *_lands_and_spells(),
        card(
            "Sol Ring",
            "lea",
            "269",
            id=SOL_RING_ALPHA,
            artist="Mark Tedin",
            illustration_id=uid("art/ring"),
            **RING,
        ),
        # A reversible printing names its card on its faces, both copies of one card.
        card(
            "Sol Ring // Sol Ring",
            "sld",
            "1011",
            key="ring/sld",
            layout="reversible_card",
            oracle_id=None,
            cmc=None,
            finishes=["foil"],
            image_uris=None,
            legalities=RING["legalities"],
            card_faces=[
                face(
                    "Sol Ring",
                    "Artifact",
                    "{T}: Add {C}{C}.",
                    "{1}",
                    oracle_id=SOL_RING,
                    artist=artist,
                    illustration_id=uid(f"art/ring/{side}"),
                    image_uris={"normal": f"https://cards.example/sld/1011-{side}.jpg"},
                )
                for side, artist in (("front", "Mark Tedin"), ("back", "Dan Frazier"))
            ],
        ),
        card(
            "Black Lotus",
            "lea",
            "232",
            legalities=legal(legacy="banned", vintage="restricted", commander="banned"),
            **LOTUS,
        ),
        # A printing no tournament allows says not legal everywhere; the card is still
        # restricted.
        card("Black Lotus", "ced", "232", border_color="gold", **LOTUS),
        card(
            "Delver of Secrets // Insectile Aberration",
            "tst",
            "2",
            layout="transform",
            cmc=1.0,
            type_line="Creature — Human Wizard // Creature — Human Insect",
            color_identity=["U"],
            keywords=["Transform", "Flying"],
            legalities=EVERYWHERE,
            image_uris=None,
            card_faces=[
                face(
                    "Delver of Secrets",
                    "Creature — Human Wizard",
                    "At the beginning of your upkeep, look at the top card of your "
                    "library.",
                    "{U}",
                    colors=["U"],
                    power="1",
                    toughness="1",
                    artist="Nils Hamm",
                    illustration_id=uid("art/delver"),
                    image_uris={"normal": "https://cards.example/tst/2-front.jpg"},
                ),
                face(
                    "Insectile Aberration",
                    "Creature — Human Insect",
                    "Flying",
                    "",
                    colors=["U"],
                    color_indicator=["U"],
                    power="3",
                    toughness="2",
                    artist="Nils Hamm",
                    illustration_id=uid("art/aberration"),
                ),
            ],
        ),
        card(
            "Valki, God of Lies // Tibalt, Cosmic Impostor",
            "tst",
            "3",
            layout="modal_dfc",
            cmc=2.0,
            type_line="Legendary Creature — God // Legendary Planeswalker — Tibalt",
            color_identity=["B", "R"],
            legalities=EVERYWHERE,
            rarity="mythic",
            card_faces=[
                face(
                    "Valki, God of Lies",
                    "Legendary Creature — God",
                    "When Valki enters, each opponent reveals their hand.",
                    "{1}{B}",
                    colors=["B"],
                    power="2",
                    toughness="1",
                ),
                face(
                    "Tibalt, Cosmic Impostor",
                    "Legendary Planeswalker — Tibalt",
                    "As Tibalt enters, you get an emblem.",
                    "{5}{B}{R}",
                    colors=["B", "R"],
                    loyalty="5",
                ),
            ],
        ),
        card(
            "Bonecrusher Giant // Stomp",
            "tst",
            "4",
            layout="adventure",
            mana_cost="{2}{R} // {1}{R}",
            cmc=3.0,
            type_line="Creature — Giant // Instant — Adventure",
            colors=["R"],
            color_identity=["R"],
            power="4",
            toughness="3",
            legalities=EVERYWHERE,
            card_faces=[
                face(
                    "Bonecrusher Giant",
                    "Creature — Giant",
                    "Whenever this becomes the target of a spell.",
                    "{2}{R}",
                ),
                face(
                    "Stomp",
                    "Instant — Adventure",
                    "Damage can't be prevented this turn.",
                    "{1}{R}",
                ),
            ],
        ),
        card(
            "Gisela, the Broken Blade",
            "tst",
            "5",
            key="gisela",
            layout="meld",
            mana_cost="{2}{W}{W}",
            cmc=4.0,
            type_line="Legendary Creature — Angel Horror",
            oracle_text="Flying, first strike, lifelink",
            colors=["W"],
            color_identity=["W"],
            legalities=ETERNAL,
            all_parts=MELD,
        ),
        card(
            "Bruna, the Fading Light",
            "tst",
            "6",
            key="bruna",
            layout="meld",
            mana_cost="{5}{W}{W}",
            cmc=7.0,
            type_line="Legendary Creature — Angel Horror",
            oracle_text="Flying, vigilance",
            colors=["W"],
            color_identity=["W"],
            legalities=ETERNAL,
            all_parts=MELD,
        ),
        # The two halves joined: no card of its own, and nothing a list is built from.
        card(
            "Brisela, Voice of Nightmares",
            "tst",
            "6b",
            key="brisela",
            layout="meld",
            cmc=11.0,
            type_line="Legendary Creature — Eldrazi Angel",
            oracle_text="Flying, first strike, vigilance, lifelink",
            colors=[],
            color_identity=["W"],
            legalities=ETERNAL,
            all_parts=MELD,
        ),
        card(
            "Akki Lavarunner // Tok-Tok, Volcano Born",
            "tst",
            "7",
            layout="flip",
            mana_cost="{3}{R}",
            cmc=4.0,
            type_line="Creature — Goblin Warrior // Legendary Creature — Goblin Shaman",
            colors=["R"],
            color_identity=["R"],
            legalities=ETERNAL,
            card_faces=[
                face(
                    "Akki Lavarunner",
                    "Creature — Goblin Warrior",
                    "Haste",
                    "{3}{R}",
                    power="1",
                    toughness="1",
                ),
                face(
                    "Tok-Tok, Volcano Born",
                    "Legendary Creature — Goblin Shaman",
                    "Protection from red",
                    "",
                ),
            ],
        ),
        card(
            "Invasion of Zendikar // Awakened Skyclave",
            "tst",
            "8",
            layout="transform",
            cmc=4.0,
            type_line="Battle — Siege // Creature — Elemental",
            color_identity=["G"],
            legalities=EVERYWHERE,
            image_uris=None,
            card_faces=[
                face(
                    "Invasion of Zendikar",
                    "Battle — Siege",
                    "When Invasion of Zendikar enters, search your library for up to "
                    "two basic land cards.",
                    "{3}{G}",
                    colors=["G"],
                    defense="3",
                    image_uris={"normal": "https://cards.example/tst/8-front.jpg"},
                ),
                face(
                    "Awakened Skyclave",
                    "Creature — Elemental",
                    "Vigilance, haste",
                    "",
                    colors=["G"],
                    color_indicator=["G"],
                    power="4",
                    toughness="4",
                ),
            ],
        ),
        card(
            "Krenko's Command",
            "tst",
            "9",
            key="command",
            mana_cost="{R}{R}",
            cmc=2.0,
            type_line="Sorcery",
            oracle_text="Create two 1/1 red Goblin creature tokens.",
            colors=["R"],
            color_identity=["R"],
            legalities=EVERYWHERE,
            all_parts=[
                {
                    "object": "related_card",
                    "id": uid("printing/command"),
                    "component": "combo_piece",
                    "name": "Krenko",
                },
                {
                    "object": "related_card",
                    "id": uid("printing/goblin/1"),
                    "component": "token",
                    "name": "Goblin",
                },
            ],
        ),
        card("Goblin", "ttst", "1", key="goblin/1", **GOBLIN),
        card(
            "Chandra, Torch of Defiance Emblem",
            "ttst",
            "3",
            layout="emblem",
            type_line="Emblem — Chandra",
            oracle_text="Whenever you cast a spell, this emblem deals 5 damage to any "
            "target.",
            colors=[],
        ),
        card(
            "Lightning Bolt // Lightning Bolt",
            "atst",
            "1",
            key="bolt/art",
            layout="art_series",
            oracle_id=uid("oracle/bolt art card"),
            type_line="Card // Card",
            card_faces=[
                face(
                    "Lightning Bolt",
                    "Card",
                    "",
                    "",
                    artist="Christopher Moeller",
                    illustration_id=uid("art/bolt/2"),
                ),
                face("Lightning Bolt", "Card", "", "", artist="Christopher Moeller"),
            ],
        ),
        # The printing other sources know too. Its Arena id is on the promo as well, so
        # that id names no one printing.
        card(
            "Lightning Bolt",
            "tst",
            "10",
            key="bolt/tst",
            finishes=["nonfoil", "foil"],
            games=["paper", "mtgo", "arena", "astral"],
            mtgo_id=41001,
            mtgo_foil_id=41002,
            arena_id=70001,
            tcgplayer_id=500001,
            cardmarket_id=600001,
            multiverse_ids=[800001],
            prices=PRICES,
            flavor_text="The sparkmage shrieked.",
            **BOLT,
        ),
        # Two printings in other languages that TCGplayer sells as one product.
        card(
            "Lightning Bolt",
            "tst",
            "10",
            key="bolt/tst/ja",
            lang="ja",
            printed_name="稲妻",
            printed_type_line="インスタント",
            printed_text="稲妻は任意の対象に３点のダメージを与える。",
            tcgplayer_id=500003,
            **BOLT,
        ),
        card(
            "Lightning Bolt",
            "tst",
            "10",
            key="bolt/tst/zhs",
            lang="zhs",
            printed_name="闪电击",
            tcgplayer_id=500003,
            **BOLT,
        ),
        card(
            "Lightning Bolt",
            "ptst",
            "10p",
            key="bolt/promo",
            promo=True,
            promo_types=["prerelease", "datestamped"],
            finishes=["foil", "etched"],
            arena_id=70001,
            tcgplayer_etched_id=500004,
            security_stamp="oval",
            rarity="rare",
            **BOLT,
        ),
    ]


def cards(day: datetime) -> list[dict]:
    """Return the printings Scryfall's bulk file held on one of the two days."""
    first = day == FIRST
    crab = "Inspiring Commander" if first else "Inspiring Captain"
    fire = legal(
        legacy="legal",
        vintage="legal",
        commander="legal",
        pauper="legal" if first else "banned",
    )
    held = [
        *_both_days(),
        # Renamed between the days: the same card, under the same id at its source.
        card(
            crab,
            "ana",
            "1",
            key="crab",
            oracle_id=uid("oracle/crab"),
            mana_cost="{4}{W}",
            cmc=5.0,
            type_line="Creature — Human Soldier",
            oracle_text="When this creature enters, draw a card.",
            colors=["W"],
            color_identity=["W"],
            games=["arena"],
            digital=True,
            arena_id=70002,
            legalities=legal(historic="legal"),
        ),
        # Banned in one format between the days.
        card(
            "Fire // Ice",
            "tst",
            "1",
            layout="split",
            mana_cost="{1}{R} // {1}{U}",
            cmc=4.0,
            type_line="Instant // Instant",
            colors=["R", "U"],
            color_identity=["R", "U"],
            legalities=fire,
            card_faces=[
                face(
                    "Fire",
                    "Instant",
                    "Fire deals 2 damage divided as you choose among one or two "
                    "targets.",
                    "{1}{R}",
                ),
                face("Ice", "Instant", "Tap target permanent.\nDraw a card.", "{1}{U}"),
            ],
        ),
        # Its id at its source changes between the days: one printing, and no day holds
        # both ids.
        card(
            "Lightning Bolt",
            "lea",
            "161",
            key="bolt/lea/first" if first else "bolt/lea/second",
            **BOLT,
        ),
        # A second token of the same record on the first day; on the second its source
        # gives it a record of its own.
        card(
            "Goblin",
            "ttst",
            "2",
            key="goblin/2",
            oracle_id=uid("oracle/Goblin") if first else uid("oracle/goblin shaman"),
            **GOBLIN,
        ),
    ]
    if first:
        held += [
            # A second record of the tst printing, folded into the first by the second
            # day.
            card(
                "Lightning Bolt",
                "tst",
                "10",
                key="bolt/tst/twin",
                multiverse_ids=[800002],
                **BOLT,
            ),
            # Withdrawn by the second day.
            card(
                "Lightning Bolt",
                "tst",
                "10",
                key="bolt/tst/de",
                lang="de",
                printed_name="Blitzschlag",
                **BOLT,
            ),
        ]
    else:
        held.append(
            card(
                "Fire // Ice",
                "ptst",
                "1p",
                key="fire/promo",
                layout="split",
                promo=True,
                legalities=fire,
            )
        )
    return held


def bulk(printings: list[dict]) -> bytes:
    """Write printings as a bulk file, one to a line."""
    return (
        "[\n"
        + ",\n".join(json.dumps(each, ensure_ascii=False) for each in printings)
        + "\n]\n"
    ).encode()


def listed(rows: list[dict], key: str = "data", **more) -> bytes:
    """Write rows as a list a source serves under a key."""
    return json.dumps(more | {key: rows}, ensure_ascii=False).encode()


def sets() -> bytes:
    """Write Scryfall's list of sets."""
    return listed(
        [
            {
                "object": "set",
                "id": set_id(code),
                "code": code,
                "name": name,
                "set_type": kind,
                "released_at": released,
                "card_count": 10,
                "digital": code == "ana",
                "foil_only": False,
                "nonfoil_only": code == "lea",
                "icon_svg_uri": f"https://svgs.example/sets/{code}.svg",
            }
            | ({"parent_set_code": parent} if parent else {})
            for code, (name, kind, released, parent) in SETS.items()
        ],
        object="list",
        has_more=False,
    )


def migrations() -> bytes:
    """Write Scryfall's changes to printings' ids, as of the second day."""
    moved = (
        ("merge", "bolt/tst/twin", "bolt/tst", "A duplicate record."),
        ("merge", "bolt/lea/first", "bolt/lea/second", "Entered again under a new id."),
        ("delete", "bolt/tst/de", None, "Not a real printing."),
    )
    return listed(
        [
            {
                "object": "migration",
                "id": uid(f"migration/{old}"),
                "performed_at": "2026-12-02",
                "migration_strategy": strategy,
                "old_scryfall_id": uid(f"printing/{old}"),
                "new_scryfall_id": new and uid(f"printing/{new}"),
                "note": note,
            }
            for strategy, old, new, note in moved
        ],
        object="list",
        has_more=False,
    )


def rulings() -> bytes:
    """Write Scryfall's bulk file of rulings.

    It has two rulings on one card, and one on a card no capture holds.
    """
    said = (
        (
            "Lightning Bolt",
            "wotc",
            "2010-06-15",
            "Any target means a creature, a player, a planeswalker, or a battle.",
        ),
        (
            "Lightning Bolt",
            "scryfall",
            "2021-03-19",
            "The damage is dealt as the spell resolves.",
        ),
        ("Storm Crow", "wotc", "2004-10-04", "Storm Crow is a bird."),
    )
    return json.dumps(
        [
            {
                "object": "ruling",
                "oracle_id": uid(f"oracle/{name}"),
                "source": source,
                "published_at": day,
                "comment": text,
            }
            for name, source, day, text in said
        ]
    ).encode()


def _mtgjson_card(key: str, name: str, **more) -> dict:
    return {
        "uuid": uid(f"mtgjson/{key}"),
        "name": name,
        "identifiers": {"scryfallId": uid(f"printing/{key}")},
    } | more


PACK = uid("mtgjson/sealed/pack")
SHEETS = {
    "common": {"bolt/tst": 3, "command": 2},
    "rare": {"Valki, God of Lies // Tibalt, Cosmic Impostor/tst/3/en": 1, "gisela": 2},
    "foil": {"bolt/tst": 1},
}


def mtgjson() -> bytes:
    """Write MTGJSON's file of every printing, packed as it is served.

    It holds two sets, one with packs.
    """
    fire = "Fire // Ice/tst/1/en"
    sealed = [
        {
            "uuid": PACK,
            "name": "Test Set Draft Booster Pack",
            "category": "booster_pack",
            "subtype": "draft",
            "cardCount": 15,
            "releaseDate": "2026-01-16",
            "identifiers": {"tcgplayerProductId": "900001"},
            "contents": {"pack": [{"code": "draft", "set": "tst"}]},
        },
        {
            "uuid": uid("mtgjson/sealed/box"),
            "name": "Test Set Draft Booster Box",
            "category": "booster_box",
            "subtype": "draft",
            "releaseDate": "2026-01-16",
            "identifiers": {"tcgplayerProductId": "900002", "mcmId": "600900"},
            "contents": {
                "sealed": [
                    {
                        "count": 36,
                        "name": "Test Set Draft Booster Pack",
                        "set": "tst",
                        "uuid": PACK,
                    }
                ]
            },
        },
        {
            "uuid": uid("mtgjson/sealed/bundle"),
            "name": "Test Set Bundle",
            "category": "bundle",
            "releaseDate": "2026-01-16",
            "contents": {
                "sealed": [
                    {
                        "count": 8,
                        "name": "Test Set Draft Booster Pack",
                        "set": "tst",
                        "uuid": PACK,
                    }
                ],
                "card": [
                    {
                        "uuid": uid("mtgjson/bolt/promo"),
                        "foil": True,
                        "name": "Lightning Bolt",
                        "set": "ptst",
                    }
                ],
                "other": [{"name": "Spindown life counter"}],
                # One of two promos, which the buyer cannot choose.
                "variable": [
                    {
                        "configs": [
                            {
                                "card": [
                                    {
                                        "uuid": uid(f"mtgjson/{fire}/a"),
                                        "name": "Fire // Ice",
                                        "set": "tst",
                                    }
                                ]
                            },
                            {
                                "card": [
                                    {
                                        "uuid": uid("mtgjson/command"),
                                        "name": "Krenko's Command",
                                        "set": "tst",
                                    }
                                ]
                            },
                        ]
                    }
                ],
            },
        },
        {
            "uuid": uid("mtgjson/sealed/deck"),
            "name": "Test Set Starter Deck",
            "category": "deck",
            "subtype": "starter",
            "cardCount": 60,
            "contents": {"deck": [{"name": "Test Deck", "set": "tst"}]},
        },
    ]
    booster = {
        "draft": {
            "boosters": [
                {"contents": {"common": 10, "rare": 1, "foil": 1}, "weight": 7},
                {"contents": {"common": 11, "rare": 1}, "weight": 1},
            ],
            "boostersTotalWeight": 8,
            "sheets": {
                name: {
                    "cards": {
                        uid(f"mtgjson/{key}"): weight for key, weight in held.items()
                    },
                    "foil": name == "foil",
                    "totalWeight": sum(held.values()),
                }
                for name, held in SHEETS.items()
            },
        }
    }
    tst = {
        "code": "TST",
        "name": "Test Set",
        "releaseDate": "2026-01-16",
        "cards": [
            _mtgjson_card(
                "bolt/tst",
                "Lightning Bolt",
                foreignData=[
                    {
                        "language": "Japanese",
                        "name": "稲妻",
                        "type": "インスタント",
                        "text": "稲妻は任意の対象に３点のダメージを与える。",
                    },
                    {
                        "language": "German",
                        "name": "Blitzschlag",
                        "type": "Spontanzauber",
                    },
                    {"language": "Klingon", "name": "pe'bIl"},
                ],
            ),
            {
                **_mtgjson_card(fire, "Fire // Ice", side="a", faceName="Fire"),
                "uuid": uid(f"mtgjson/{fire}/a"),
                "foreignData": [
                    {
                        "language": "German",
                        "name": "Feuer // Eis",
                        "faceName": "Feuer",
                        "type": "Spontanzauber",
                    }
                ],
            },
            {
                **_mtgjson_card(fire, "Fire // Ice", side="b", faceName="Ice"),
                "uuid": uid(f"mtgjson/{fire}/b"),
                "foreignData": [
                    {
                        "language": "German",
                        "name": "Feuer // Eis",
                        "faceName": "Eis",
                        "type": "Spontanzauber",
                    }
                ],
            },
            _mtgjson_card("command", "Krenko's Command"),
            _mtgjson_card(
                "Valki, God of Lies // Tibalt, Cosmic Impostor/tst/3/en",
                "Valki, God of Lies",
                side="a",
            ),
            _mtgjson_card("gisela", "Gisela, the Broken Blade"),
            # A printing Scryfall's captures do not hold.
            _mtgjson_card("storm crow", "Storm Crow"),
        ],
        "sealedProduct": sealed,
        "booster": booster,
    }
    promos = {
        "code": "PTST",
        "name": "Test Set Promos",
        "cards": [_mtgjson_card("bolt/promo", "Lightning Bolt")],
    }
    whole = {
        "meta": {"date": "2026-12-02", "version": "5.2.2+20261202"},
        "data": {"TST": tst, "PTST": promos},
    }
    return lzma.compress(json.dumps(whole, ensure_ascii=False).encode(), preset=6)


def tcgcsv() -> bytes:
    """Write tcgcsv's products of one group.

    They are a matched single, an unmatched one, a shared one, and a pack.
    """
    named = {
        500001: "Lightning Bolt",
        500002: "Storm Crow",
        500003: "Lightning Bolt (Foreign)",
        900001: "Draft Booster",
    }
    return listed(
        [
            {"productId": number, "name": name, "categoryId": 1, "groupId": 100}
            for number, name in named.items()
        ],
        "results",
        success=True,
        errors=[],
    )


def cardmarket() -> bytes:
    """Write Cardmarket's list of Magic singles: one matched, one not."""
    named = {600001: "Lightning Bolt", 600002: "Storm Crow"}
    return listed(
        [
            {"idProduct": number, "name": name, "idCategory": 1, "idExpansion": 7}
            for number, name in named.items()
        ],
        "products",
        version=1,
        createdAt="2026-12-02T02:45:12+0100",
    )


def captures() -> list[tuple[str, str, str, bytes, datetime]]:
    """Return every capture of the two days.

    Each gives its source, feed, address, body, and its source's stamp.
    """
    # The price lists and event pages are written from the catalog's own names and ids.
    from tests.build import events, prices

    early = SECOND.replace(hour=2, minute=45)
    return (
        prices.captures()
        + events.captures()
        + [
            (
                "scryfall",
                "sets",
                "https://api.scryfall.com/sets",
                sets(),
                FIRST.replace(hour=9, minute=0),
            ),
            *(
                (
                    "scryfall",
                    "bulk/default_cards",
                    f"https://data.scryfall.io/default-cards/default-cards-{day:%Y%m%d%H%M%S}.json",
                    bulk(cards(day)),
                    day,
                )
                for day in DAYS
            ),
            (
                "scryfall",
                "migrations",
                "https://api.scryfall.com/migrations",
                migrations(),
                SECOND.replace(hour=9, minute=0),
            ),
            (
                "scryfall",
                "bulk/rulings",
                f"https://data.scryfall.io/rulings/rulings-{SECOND:%Y%m%d}.json",
                rulings(),
                SECOND.replace(hour=9, minute=30),
            ),
            (
                "mtgjson",
                "AllPrintings.json.xz",
                "https://mtgjson.com/api/v5/AllPrintings.json.xz",
                mtgjson(),
                early,
            ),
            (
                "tcgcsv",
                "1/100/products",
                "https://tcgcsv.com/tcgplayer/1/100/products",
                tcgcsv(),
                SECOND.replace(hour=8),
            ),
            (
                "cardmarket",
                "products-singles/1",
                "https://downloads.s3.cardmarket.com/productCatalog/productList/products_singles_1.json",
                cardmarket(),
                early,
            ),
        ]
    )


STORE = Path(__file__).parents[1] / "fixtures" / "captures" / "catalog"
"""The two days as a capture store kept in the repository, so a build reads files a
writer made. ``python -m tests.build.catalog`` builds it again."""


def store(
    root: Path, held: list[tuple[str, str, str, bytes, datetime]] | None = None
) -> None:
    """Store captures as their collectors would have; the two days' unless given."""
    from tests.build import owner

    layout = files.layout(root)
    for source, feed, url, body, at in captures() if held is None else held:
        with Writer(layout, source, defined(source).store, COLLECTOR) as writer:
            writer.exchange(feed, fetched(url, body, at), at, at)
    for source, feed, body, at in owner.captures() if held is None else ():
        with Writer(layout, source, places.OWNER, OWNER) as writer:
            writer.resource(
                feed,
                f"urn:riffle:{source}:{feed}",
                body,
                Stamp(at, "the file's modified time"),
                at,
            )
    # The locks are a run's, not the store's.
    shutil.rmtree(layout.root / "state", ignore_errors=True)


if __name__ == "__main__":
    shutil.rmtree(STORE, ignore_errors=True)
    store(STORE)
