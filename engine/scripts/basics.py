"""The basic rules no other table shows.

They cover colours, owners, card types, zones, the turn, and illegal actions.
"""

from helpers import (
    ANY_TARGET,
    CREATURE,
    begin,
    card,
    cast,
    end_turn,
    expect,
    gain,
    held,
    instant,
    may,
    resolve,
    scenario,
    seat,
    sorcery,
    spell,
    target,
    triggered,
    turn,
)

YOUR_LANDS = {"types": ["land"], "controller": "you"}


def enchantment(name, when, *effects):
    """Make an enchantment with one triggered ability."""
    return card("enchantment", name, "{W}", [triggered(when, *effects)])


def yours(step):
    """Write the beginning of one of the controller's steps."""
    return {"begins": {"step": step, "whose": "you"}}


def flip(won, lost):
    """Flip a coin: one player loses life if it is won, the other if it is lost."""
    loses = {"lose_life": {"who": won, "amount": 1}}
    return {
        "flip": {"won": [loses], "lost": [{"lose_life": {"who": lost, "amount": 1}}]}
    }


CARDS = [
    sorcery(
        "Grave Recall",
        "{1}{W}",
        [{"objects": {"zone": "graveyard", "owner": "you"}}],
        [{"return": {"what": {"target": 0}, "to": "battlefield"}}],
    ),
    instant(
        "Black Bane",
        "{1}{W}",
        [{"objects": {"types": ["creature"], "colours": ["black"]}}],
        [{"destroy": {"what": {"target": 0}}}],
    ),
    instant(
        "Goblin Bane",
        "{B}",
        [{"objects": {"types": ["creature"], "subtypes": ["goblin"]}}],
        [{"destroy": {"what": {"target": 0}}}],
    ),
    instant(
        "Bottom Lesson",
        "{U}",
        [CREATURE],
        [
            {"return": {"what": {"target": 0}, "to": "library", "bottom": True}},
            {"draw": {}},
        ],
    ),
    instant("Shuffle Lesson", "{U}", [], [{"shuffle": {}}], kind="sorcery"),
    instant("Coin Lesson", "{R}", [], [flip("opponents", "you")] * 8, kind="sorcery"),
    dict(
        name="Kindred Bolt",
        type="Kindred Instant — Goblin",
        cost="{R}",
        types=["kindred", "instant"],
        subtypes=["goblin"],
        abilities=[
            spell([ANY_TARGET], [{"damage": {"amount": 1, "to": {"target": 0}}}])
        ],
    ),
    dict(
        name="Goblin Herald",
        type="Creature — Goblin",
        cost="{1}{R}",
        types=["creature"],
        subtypes=["goblin"],
        power=1,
        toughness=1,
        abilities=[
            {
                "kind": "triggered",
                "when": {"casts": {"who": "you", "what": {"subtypes": ["goblin"]}}},
                "effects": [gain(1)],
            }
        ],
    ),
    enchantment(
        "Morning Ledger",
        yours("upkeep"),
        gain({"count": {**YOUR_LANDS, "tapped": False}}),
        {
            "lose_life": {
                "who": "you",
                "amount": {"count": {"zone": "hand", "owner": "you"}},
            }
        },
    ),
    enchantment("Battle Herald", yours("beginning_of_combat"), gain(1)),
    enchantment(
        "Twilight Ledger",
        yours("end"),
        gain(
            {
                "count": {
                    "types": ["creature"],
                    "controller": "you",
                    "power": {"at_least": 4},
                }
            }
        ),
    ),
]

SCENARIOS = [
    scenario(
        "colours-from-the-mana-cost",
        ["105.2", "105.2c"],
        "An object is the colours of the mana symbols in its mana cost. A spell that "
        "destroys a black creature may target the creature whose cost is {B}, and not "
        "a green one or a colourless artifact creature, so once the black one is gone "
        "it has no target and cannot be cast.",
        [
            seat(
                ["Plains", "Plains", "Plains", "Plains"], ["Black Bane", "Black Bane"]
            ),
            seat(["Black Adept", "Grizzly Bears", "Artifact Adept"]),
        ],
        [
            cast(0, "Black Bane"),
            resolve(),
            expect(
                absent=["Black Adept"],
                battlefield=[{"name": "Grizzly Bears"}, {"name": "Artifact Adept"}],
            ),
            expect(cannot=[may(0, cast="Black Bane")]),
        ],
    ),
    scenario(
        "owner-and-controller",
        ["108.3", "109.4"],
        "A creature that one player gains control of is controlled by that player and "
        "still owned by the player who started the game with it. When it dies, it goes "
        "to its owner's graveyard, not its controller's.",
        [
            seat(
                ["Island", "Island", "Island", "Island", "Mountain"],
                ["Control Magic", "Lightning Bolt"],
            ),
            seat(["Grizzly Bears"]),
        ],
        [
            cast(0, "Control Magic"),
            resolve(),
            expect(battlefield=[{"name": "Grizzly Bears", "controller": 0}]),
            cast(0, "Lightning Bolt", target("Grizzly Bears")),
            resolve(),
            expect(
                graveyard=[2, 1], zones=[held("Grizzly Bears", "graveyard", owner=1)]
            ),
        ],
    ),
    scenario(
        "a-spell-is-controlled-by-its-caster",
        ["112.2", "117.1a"],
        "A spell's controller is the player who cast it, in any player's turn. A "
        "player casts an instant in the other player's turn: their own creature that "
        "watches them cast one triggers, and the other player's does not.",
        [seat(["Guttersnipe"]), seat(["Guttersnipe", "Mountain"], ["Lightning Bolt"])],
        [
            cast(1, "Lightning Bolt", target("player 0")),
            expect(stack=["ability of Guttersnipe", "Lightning Bolt"]),
            resolve(times=2),
            expect(life=[15, 20], stack=[]),
        ],
    ),
    scenario(
        "card-types-and-subtypes",
        ["205.2b", "205.3a"],
        "An artifact creature is both an artifact and a creature, so a spell that "
        "destroys an artifact may target it. A creature's subtypes are read from its "
        "type line: a spell that destroys a Goblin may target a Goblin Shaman and not "
        "a Bear.",
        [
            seat(["Plains", "Plains", "Swamp"], ["Disenchant", "Goblin Bane"]),
            seat(["Artifact Adept", "Guttersnipe", "Grizzly Bears"]),
        ],
        [
            cast(0, "Disenchant"),
            resolve(),
            cast(0, "Goblin Bane"),
            resolve(),
            expect(
                absent=["Artifact Adept", "Guttersnipe"],
                battlefield=[{"name": "Grizzly Bears"}],
            ),
        ],
    ),
    scenario(
        "sorceries-only-with-an-empty-stack",
        ["307.1"],
        "A sorcery may be cast only in its caster's main phase while the stack is "
        "empty: not while the caster's own instant waits on the stack, and not in "
        "another player's turn.",
        [
            seat(
                ["Mountain", "Mountain", "Mountain", "Mountain"],
                ["Lightning Bolt", "Threaten"],
            ),
            seat(["Grizzly Bears"]),
        ],
        [
            cast(0, "Lightning Bolt", target("player 1")),
            expect(cannot=[may(0, cast="Threaten")]),
            resolve(),
            expect(can=[may(0, cast="Threaten")]),
            turn(1, until="precombat_main"),
            expect(cannot=[may(0, cast="Threaten")]),
        ],
    ),
    scenario(
        "instants-and-sorceries-never-enter",
        ["304.4", "307.4"],
        "An instant or a sorcery that an effect would put onto the battlefield stays "
        "where it is: here a Lightning Bolt and then a sorcery stay in the graveyard.",
        [
            seat(
                ["Plains", "Plains", "Plains", "Plains"],
                ["Grave Recall", "Grave Recall"],
                graveyard=["Lightning Bolt"],
            ),
            seat(),
        ],
        [
            cast(0, "Grave Recall"),
            resolve(),
            expect(
                zones=[
                    held("Lightning Bolt", "graveyard"),
                    held("Grave Recall", "graveyard"),
                ]
            ),
            cast(0, "Grave Recall", target("Grave Recall")),
            resolve(),
            expect(
                stack=[],
                zones=[held("Lightning Bolt", "graveyard")],
                absent=["Grave Recall"],
            ),
        ],
    ),
    scenario(
        "a-library-keeps-its-order",
        ["401.2", "121.1"],
        "A library keeps its order: a card put on the bottom stays under the others, "
        "and a player draws the top card.",
        [
            seat(
                ["Island", "Grizzly Bears"],
                ["Bottom Lesson"],
                library=["Swamp", "Forest", "Mountain"],
            ),
            seat(),
        ],
        [
            cast(0, "Bottom Lesson"),
            resolve(),
            expect(
                hand=[1, 0],
                zones=[
                    held("Swamp", "hand"),
                    held("Forest", "library", place=0),
                    held("Mountain", "library", place=1),
                    held("Grizzly Bears", "library", place=2),
                ],
            ),
        ],
    ),
    scenario(
        "a-graveyard-keeps-its-order",
        ["404.1", "404.2"],
        "An instant goes on top of its owner's graveyard as it finishes resolving, so "
        "the card put there last is on top.",
        [
            seat(
                ["Forest", "Mountain", "Grizzly Bears"],
                ["Lightning Bolt", "Giant Growth"],
            ),
            seat(),
        ],
        [
            cast(0, "Lightning Bolt", target("player 1")),
            resolve(),
            cast(0, "Giant Growth"),
            resolve(),
            expect(
                zones=[
                    held("Giant Growth", "graveyard", place=0),
                    held("Lightning Bolt", "graveyard", place=1),
                ]
            ),
        ],
    ),
    scenario(
        "the-beginning-phase-in-order",
        ["501.1", "502.3", "503.1", "504.1"],
        "The beginning phase is the untap, upkeep, and draw steps, in that order. An "
        "ability that triggers at the beginning of the upkeep gains life for each "
        "untapped land and loses life for each card in hand: the two lands untapped "
        "before it and the card drawn after it make it a gain of 2.",
        [
            seat(
                [
                    "Morning Ledger",
                    {"card": "Plains", "tapped": True},
                    {"card": "Plains", "tapped": True},
                ],
                library=["Island"],
            ),
            seat(),
        ],
        [
            turn(0, until="precombat_main"),
            expect(
                life=[22, 20],
                hand=[1, 0],
                battlefield=[{"name": "Plains", "count": 2, "tapped": False}],
            ),
        ],
        active=1,
    ),
    scenario(
        "a-land-only-in-a-main-phase-with-an-empty-stack",
        ["505.6b", "116.2a"],
        "The active player may play a land only in a main phase, with priority, while "
        "the stack is empty: not while their instant waits on the stack, and not in "
        "the beginning of combat step.",
        [seat(["Mountain"], ["Forest", "Lightning Bolt"]), seat()],
        [
            expect(can=[may(0, play="Forest")]),
            cast(0, "Lightning Bolt", target("player 1")),
            expect(cannot=[may(0, play="Forest")]),
            resolve(),
            begin("beginning_of_combat"),
            expect(cannot=[may(0, play="Forest")]),
        ],
    ),
    scenario(
        "beginning-of-combat-trigger",
        ["507.2", "506.1"],
        "An ability that triggers at the beginning of combat on its controller's turn "
        "triggers as the beginning of combat step begins, and the active player gets "
        "priority with it on the stack.",
        [seat(["Battle Herald"]), seat()],
        [
            begin("beginning_of_combat"),
            expect(stack=["ability of Battle Herald"]),
            resolve(),
            expect(life=[21, 20]),
        ],
    ),
    scenario(
        "the-ending-phase-in-order",
        ["512.1", "513.1", "514.2"],
        "The ending phase is the end step, then the cleanup step. An ability that "
        "triggers at the beginning of the end step sees a creature still given +3/+3 "
        "until end of turn; the cleanup step then ends the effect.",
        [
            seat(["Twilight Ledger", "Grizzly Bears", "Forest"], ["Giant Growth"]),
            seat(),
        ],
        [
            cast(0, "Giant Growth"),
            resolve(),
            begin("end"),
            resolve(),
            expect(
                life=[21, 20],
                battlefield=[{"name": "Grizzly Bears", "power": 5, "toughness": 5}],
            ),
            end_turn(),
            expect(battlefield=[{"name": "Grizzly Bears", "power": 2, "toughness": 2}]),
        ],
    ),
    scenario(
        "as-much-as-possible",
        ["609.3"],
        "An effect that tells a player to discard two cards when they hold one does as "
        "much as it can: the player discards the one.",
        [seat(["Swamp", "Swamp"], ["Discard Lesson"]), seat(hand=["Grizzly Bears"])],
        [
            cast(0, "Discard Lesson", target("player 1")),
            resolve(),
            expect(hand=[0, 0], zones=[held("Grizzly Bears", "graveyard")]),
        ],
    ),
    scenario(
        "illegal-cast-undone",
        ["734.1", "734.2"],
        "A player who starts to cast a spell and cannot finish undoes the whole of it: "
        "Lotus Petal sacrificed for green mana cannot pay for Lightning Bolt with a "
        "Forest beside it, so the Petal is back and the Bolt is in hand. The player "
        "keeps priority and casts it again the legal way.",
        [seat(["Lotus Petal", "Forest"], ["Lightning Bolt"]), seat()],
        [
            cast(
                0,
                "Lightning Bolt",
                target("player 1"),
                {"tap": "Lotus Petal"},
                {"colour": "G"},
                illegal=True,
            ),
            expect(
                life=[20, 20],
                hand=[1, 0],
                pool=[0, 0],
                battlefield=[
                    {"name": "Lotus Petal"},
                    {"name": "Forest", "tapped": False},
                ],
            ),
            cast(
                0,
                "Lightning Bolt",
                target("player 1"),
                {"tap": "Lotus Petal"},
                {"colour": "R"},
            ),
            resolve(),
            expect(life=[20, 17], absent=["Lotus Petal"]),
        ],
    ),
    scenario(
        "shuffle",
        ["701.24a"],
        "To shuffle a library is to put its cards in a random order: the same cards, "
        "in an order the game's seeded stream decides.",
        [
            seat(
                ["Island"],
                ["Shuffle Lesson"],
                library=["Plains", "Swamp", "Mountain", "Forest", "Grizzly Bears"],
            ),
            seat(),
        ],
        [
            cast(0, "Shuffle Lesson"),
            resolve(),
            expect(
                library=[5, 0],
                zones=[
                    held("Swamp", "library", place=0),
                    held("Mountain", "library", place=1),
                    held("Forest", "library", place=2),
                    held("Plains", "library", place=3),
                    held("Grizzly Bears", "library", place=4),
                ],
            ),
        ],
    ),
    scenario(
        "coin-flips",
        ["705.1", "705.2"],
        "A player who flips a coin wins or loses the flip, each as likely as the "
        "other. Eight flips, one life lost by the opponent for each won and by the "
        "player for each lost, take eight life in all.",
        [seat(["Mountain"], ["Coin Lesson"]), seat()],
        [cast(0, "Coin Lesson"), resolve(), expect(life=[15, 17])],
    ),
    scenario(
        "kindred",
        ["308.1", "308.2"],
        "A kindred instant is cast and resolves as an instant, at any time its caster "
        "has priority, and goes to the graveyard. It has the creature type on its type "
        "line, so an ability that watches a Goblin spell being cast triggers.",
        [seat(["Goblin Herald", "Mountain"], ["Kindred Bolt"]), seat()],
        [
            cast(0, "Kindred Bolt", target("player 1")),
            expect(stack=["ability of Goblin Herald", "Kindred Bolt"]),
            resolve(times=2),
            expect(life=[21, 19], stack=[], zones=[held("Kindred Bolt", "graveyard")]),
        ],
        active=1,
    ),
]
