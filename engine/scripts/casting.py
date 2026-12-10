"""Casting from exile and at other times, and face-down spells and permanents.

It also covers paying with other things.
"""

from functools import partial

from helpers import (
    ANY_TARGET,
    activate,
    begin,
    cast,
    chosen,
    creature,
    end_turn,
    expect,
    held,
    instant,
    kw,
    may,
    play,
    resolve,
    scenario,
    seat,
    sorcery,
    spell,
    tap_for,
    target,
    turn,
    turn_face_up,
)

shapeshifter = partial(creature, subtypes=("shapeshifter",))


def mana(cost):
    """Write a cost in mana alone."""
    return {"mana": cost}


def burn(name, kind, cost, amount, *abilities):
    """Make an instant or a sorcery that deals damage to any target."""
    damage = {"damage": {"amount": amount, "to": {"target": 0}}}
    return instant(name, cost, [ANY_TARGET], [damage], *abilities, kind=kind)


TURNED_UP = {
    "kind": "triggered",
    "when": {"turned_face_up": {"what": "this"}},
    "effects": [{"gain_life": {"amount": 2}}],
}
FACE_DOWN = {
    "name": "",
    "power": 2,
    "toughness": 2,
    "types": ["creature"],
    "subtypes": [],
}

CARDS = [
    sorcery("Rummage Lesson", "{R}", [], [{"discard": {"who": "you"}}, {"draw": {}}]),
    burn("Madness Lesson", "sorcery", "{2}{R}", 3, kw("madness", cost=mana("{R}"))),
    burn("Foretell Lesson", "instant", "{2}{R}", 3, kw("foretell", cost=mana("{R}"))),
    burn("Plot Lesson", "instant", "{3}{R}", 4, kw("plot", cost=mana("{1}{R}"))),
    shapeshifter(
        "Suspended Wurm", "{5}{G}", 5, 5, kw("suspend", amount=2, cost=mana("{G}"))
    ),
    shapeshifter(
        "Morph Adept", "{4}{G}", 4, 4, kw("morph", cost=mana("{1}{G}")), TURNED_UP
    ),
    shapeshifter("Disguise Adept", "{4}{G}", 4, 4, kw("disguise", cost=mana("{1}{G}"))),
    sorcery("Manifest Lesson", "{1}{U}", [], [{"manifest": {}}]),
    sorcery("Cloak Lesson", "{1}{U}", [], [{"manifest": {"face_down": "ward"}}]),
    sorcery(
        "Convoke Lesson", "{3}{W}", [], [{"gain_life": {"amount": 4}}], kw("convoke")
    ),
    sorcery("Delve Lesson", "{4}{U}", [], [{"draw": {"count": 2}}], kw("delve")),
    dict(
        name="Sunburst Engine",
        type="Artifact Creature — Construct",
        cost="{4}",
        types=["artifact", "creature"],
        subtypes=["construct"],
        power=0,
        toughness=0,
        abilities=[kw("sunburst")],
    ),
    dict(
        name="Sunburst Coil",
        type="Artifact",
        cost="{3}",
        types=["artifact"],
        abilities=[kw("sunburst")],
    ),
    dict(
        name="Fused Tester",
        type="Sorcery // Sorcery",
        cost="{R}",
        types=["sorcery"],
        abilities=[
            spell([], [{"lose_life": {"who": "opponents", "amount": 2}}]),
            kw("fuse"),
        ],
        back=dict(
            name="Mended Tester",
            cost="{G}",
            types=["sorcery"],
            abilities=[spell([], [{"gain_life": {"amount": 2}}])],
        ),
        back_kind="split",
    ),
    shapeshifter(
        "Lesson Companion",
        "{1}{G}{G}",
        3,
        3,
        kw("companion", filter={"mana_value": {"at_most": 2}}),
    ),
    shapeshifter(
        "Proud Companion",
        "{3}{G}{G}",
        5,
        5,
        kw("companion", filter={"mana_value": {"at_least": 5}}),
    ),
    sorcery(
        "Replicate Lesson",
        "{1}{R}",
        [],
        [{"lose_life": {"who": "opponents", "amount": 1}}],
        kw("replicate", cost=mana("{R}")),
    ),
    sorcery(
        "Improvise Lesson", "{3}{U}", [], [{"draw": {"count": 2}}], kw("improvise")
    ),
    dict(name="Tester Relic", type="Artifact", cost="{1}", types=["artifact"]),
    shapeshifter(
        "Megamorph Adept", "{3}{G}", 3, 3, kw("megamorph", cost=mana("{1}{G}"))
    ),
    sorcery("Dread Lesson", "{1}{B}", [], [{"manifest": {"among": 2}}]),
    dict(name="Barren Tester", type="Land", types=["land"], abilities=[tap_for("{C}")]),
    sorcery(
        "Colourless Convoke",
        "{1}{C}",
        [],
        [{"gain_life": {"amount": 2}}],
        kw("convoke"),
    ),
    sorcery("Colourless Delve", "{1}{C}", [], [{"draw": {}}], kw("delve")),
    dict(
        name="Verdant Chorus",
        type="Enchantment",
        cost="{G}",
        types=["enchantment"],
        abilities=[
            {
                "kind": "triggered",
                "when": {
                    "tapped_for_mana": {
                        "what": {"each": {"subtypes": ["forest"], "controller": "you"}}
                    }
                },
                "effects": [
                    {
                        "add_mana": {
                            "mana": "{G}",
                            "times": {
                                "count": {"types": ["creature"], "controller": "you"}
                            },
                        }
                    }
                ],
            }
        ],
    ),
]

SCENARIOS = [
    scenario(
        "keyword-madness",
        ["702.35a", "614.1a", "603.2"],
        "A card with madness that is discarded goes to exile instead, and its owner "
        "may cast it for its madness cost as the madness ability resolves, then and "
        "only then. Cast, it resolves like any spell; it is not castable from exile "
        "while the ability waits on the stack.",
        [
            seat(
                ["Mountain", "Mountain"],
                ["Rummage Lesson", "Madness Lesson"],
                library=["Mountain"],
            ),
            seat(),
        ],
        [
            cast(0, "Rummage Lesson"),
            resolve(),
            expect(
                stack=["ability of Madness Lesson"],
                zones=[held("Madness Lesson", "exile")],
                hand=[1, 0],
                cannot=[may(0, cast="Madness Lesson")],
            ),
            resolve("yes", target("player 1")),
            expect(
                stack=["Madness Lesson"],
                battlefield=[{"name": "Mountain", "count": 2, "tapped": True}],
            ),
            resolve(),
            expect(stack=[], life=[20, 17], graveyard=[2, 0]),
        ],
    ),
    scenario(
        "keyword-madness-declined",
        ["702.35a"],
        "When the owner of a card exiled by madness does not cast it as the madness "
        "ability resolves, the card is put into their graveyard.",
        [
            seat(
                ["Mountain"], ["Rummage Lesson", "Madness Lesson"], library=["Mountain"]
            ),
            seat(),
        ],
        [
            cast(0, "Rummage Lesson"),
            resolve(),
            resolve("no"),
            expect(
                stack=[], zones=[held("Madness Lesson", "graveyard")], graveyard=[2, 0]
            ),
        ],
    ),
    scenario(
        "keyword-foretell",
        ["702.143a", "116.2h", "406.3"],
        "During its owner's turn, a card with foretell may be exiled face down from "
        "the hand for {2}, a special action that does not use the stack. On a later "
        "turn it may be cast from exile for its foretell cost, and not in the turn it "
        "was foretold.",
        [
            seat(
                ["Mountain", "Mountain", "Mountain"],
                ["Foretell Lesson"],
                library=["Mountain"],
            ),
            seat(library=["Mountain"]),
        ],
        [
            activate(0, "Foretell Lesson"),
            expect(
                stack=[],
                hand=[0, 0],
                zones=[held("Foretell Lesson", "exile")],
                battlefield=[{"name": "Mountain", "count": 2, "tapped": True}],
                cannot=[may(0, cast="Foretell Lesson")],
            ),
            turn(1, until="upkeep"),
            expect(can=[may(0, cast="Foretell Lesson")]),
            cast(0, "Foretell Lesson", target("player 1"), alternative="foretell"),
            expect(battlefield=[{"name": "Mountain", "count": 3, "tapped": True}]),
            resolve(),
            expect(stack=[], life=[20, 17], graveyard=[1, 0]),
        ],
    ),
    scenario(
        "keyword-plot",
        ["702.170a", "116.2k"],
        "A card with plot may be exiled from the hand for its plot cost when its owner "
        "could cast a sorcery. On a later turn its owner may cast it from exile "
        "without paying its mana cost, and only when they could cast a sorcery, though "
        "it is an instant.",
        [
            seat(
                ["Mountain", "Mountain"],
                ["Plot Lesson"],
                library=["Mountain", "Mountain"],
            ),
            seat(library=["Mountain"]),
        ],
        [
            activate(0, "Plot Lesson"),
            expect(
                stack=[],
                zones=[held("Plot Lesson", "exile")],
                cannot=[may(0, cast="Plot Lesson")],
            ),
            turn(1),
            turn(0, until="upkeep"),
            expect(cannot=[may(0, cast="Plot Lesson")]),
            begin("precombat_main"),
            expect(can=[may(0, cast="Plot Lesson")]),
            cast(0, "Plot Lesson", target("player 1"), alternative="plot"),
            expect(battlefield=[{"name": "Mountain", "count": 2, "tapped": False}]),
            resolve(),
            expect(stack=[], life=[20, 16]),
        ],
    ),
    scenario(
        "keyword-suspend",
        ["702.62a", "702.62b", "116.2f"],
        "A card with suspend may be exiled from the hand with time counters for its "
        "suspend cost when it could be cast. At the beginning of each of its owner's "
        "upkeeps a time counter is removed; when the last is removed, its owner may "
        "cast it without paying its mana cost, and a creature cast so has haste.",
        [
            seat(
                ["Forest"], ["Suspended Wurm"], library=["Forest", "Forest", "Forest"]
            ),
            seat(library=["Forest", "Forest"]),
        ],
        [
            activate(0, "Suspended Wurm"),
            expect(
                stack=[],
                hand=[0, 0],
                zones=[held("Suspended Wurm", "exile", counters={"time": 2})],
            ),
            turn(1),
            turn(0, until="precombat_main"),
            expect(
                stack=[], zones=[held("Suspended Wurm", "exile", counters={"time": 1})]
            ),
            turn(1),
            turn(0, "yes", until="precombat_main"),
            expect(
                stack=[],
                battlefield=[
                    {"name": "Suspended Wurm", "power": 5, "keywords": ["haste"]}
                ],
                can_attack=["Suspended Wurm"],
            ),
        ],
    ),
    scenario(
        "keyword-morph",
        ["702.37a", "708.2", "708.4", "708.8", "116.2b"],
        "A card with morph may be cast face down for {3} as a 2/2 creature with no "
        "name, colour, mana cost, or abilities. Its controller may turn it face up at "
        "any time they have priority by paying its morph cost, a special action that "
        "does not use the stack; abilities that trigger on its being turned face up "
        "then trigger.",
        [seat(["Forest"] * 5, ["Morph Adept"]), seat()],
        [
            cast(0, "Morph Adept", alternative="morph"),
            expect(
                stack=[""], battlefield=[{"name": "Forest", "count": 3, "tapped": True}]
            ),
            resolve(),
            expect(
                battlefield=[{**FACE_DOWN, "colours": [], "abilities": 0}],
                absent=["Morph Adept"],
            ),
            turn_face_up(0, "Morph Adept"),
            expect(
                stack=["ability of Morph Adept"],
                battlefield=[
                    {"name": "Morph Adept", "power": 4, "toughness": 4},
                    {"name": "Forest", "tapped": True},
                ],
            ),
            resolve(),
            expect(life=[22, 20]),
        ],
    ),
    scenario(
        "keyword-disguise",
        ["702.168a", "708.2"],
        "A card with disguise is cast face down like a card with morph, but the "
        "face-down creature has ward {2}.",
        [seat(["Forest"] * 3, ["Disguise Adept"]), seat()],
        [
            cast(0, "Disguise Adept", alternative="disguise"),
            resolve(),
            expect(battlefield=[{**FACE_DOWN, "keywords": ["ward"]}]),
        ],
    ),
    scenario(
        "manifest-and-cloak",
        ["701.40a", "701.40b", "701.58a", "708.2"],
        "To manifest is to put the top card of the library onto the battlefield face "
        "down as a 2/2 creature, and to cloak is the same with ward {2}. A face-down "
        "creature card so put may be turned face up for its mana cost; a card that is "
        "not a creature may not.",
        [
            seat(
                ["Island", "Island", "Island", "Island", "Forest", "Forest"],
                ["Manifest Lesson", "Cloak Lesson"],
                library=["Grizzly Bears", "Lightning Bolt"],
            ),
            seat(),
        ],
        [
            cast(0, "Manifest Lesson"),
            resolve(),
            cast(0, "Cloak Lesson"),
            resolve(),
            expect(
                library=[0, 0],
                battlefield=[
                    {**FACE_DOWN, "count": 2},
                    {**FACE_DOWN, "count": 1, "keywords": ["ward"]},
                ],
                cannot=[{"player": 0, "turn_face_up": "Lightning Bolt"}],
                can=[{"player": 0, "turn_face_up": "Grizzly Bears"}],
            ),
            turn_face_up(0, "Grizzly Bears", mana_cost=True),
            expect(
                battlefield=[
                    {"name": "Grizzly Bears", "power": 2, "tapped": False},
                    {"name": "Forest", "count": 2, "tapped": True},
                    {**FACE_DOWN, "count": 1},
                ]
            ),
        ],
    ),
    scenario(
        "keyword-convoke",
        ["702.51a", "601.2h"],
        "Each creature its controller taps while casting a spell with convoke pays for "
        "one generic mana or one mana of that creature's colour.",
        [
            seat(
                ["Exalted Adept", "Grizzly Bears", "Raging Goblin", "Llanowar Elves"],
                ["Convoke Lesson"],
            ),
            seat(),
        ],
        [
            expect(can=[may(0, cast="Convoke Lesson")]),
            cast(0, "Convoke Lesson"),
            expect(
                battlefield=[
                    {"name": "Exalted Adept", "tapped": True},
                    {"name": "Grizzly Bears", "tapped": True},
                    {"name": "Raging Goblin", "tapped": True},
                    {"name": "Llanowar Elves", "tapped": True},
                ]
            ),
            resolve(),
            expect(life=[24, 20]),
        ],
    ),
    scenario(
        "keyword-delve",
        ["702.66a", "601.2h"],
        "Each card its controller exiles from their graveyard while casting a spell "
        "with delve pays for one generic mana.",
        [
            seat(
                ["Island"],
                ["Delve Lesson"],
                graveyard=["Mountain", "Mountain", "Lightning Bolt", "Grizzly Bears"],
                library=["Island", "Island"],
            ),
            seat(),
        ],
        [
            cast(0, "Delve Lesson"),
            expect(
                graveyard=[0, 0],
                zones=[held("Lightning Bolt", "exile"), held("Grizzly Bears", "exile")],
            ),
            resolve(),
            expect(hand=[2, 0], graveyard=[1, 0]),
        ],
    ),
    scenario(
        "keyword-sunburst",
        ["702.44a", "601.2h"],
        "A permanent with sunburst enters with a +1/+1 counter for each colour of mana "
        "spent to cast it when it is a creature, and with that many charge counters "
        "otherwise.",
        [
            seat(
                ["Plains", "Island", "Swamp", "Mountain", "Forest", "Forest", "Island"],
                ["Sunburst Engine", "Sunburst Coil"],
            ),
            seat(),
        ],
        [
            cast(
                0,
                "Sunburst Engine",
                {"tap": "Plains"},
                {"tap": "Island"},
                {"tap": "Swamp"},
                {"tap": "Mountain"},
            ),
            resolve(),
            cast(
                0,
                "Sunburst Coil",
                {"tap": "Forest"},
                {"tap": "Forest"},
                {"tap": "Island"},
            ),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Sunburst Engine",
                        "power": 4,
                        "toughness": 4,
                        "counters": {"+1/+1": 4},
                    },
                    {"name": "Sunburst Coil", "counters": {"charge": 2}},
                ]
            ),
        ],
    ),
    scenario(
        "keyword-fuse",
        ["702.102a", "702.102c", "702.102d"],
        "A split card with fuse may be cast from the hand as both its halves, for both "
        "their mana costs. As it resolves, the first half's instructions are followed, "
        "then the second's.",
        [seat(["Mountain", "Forest"], ["Fused Tester"]), seat()],
        [
            {"cast": {"player": 0, "card": "Fused Tester", "fused": True}},
            expect(
                stack=["Fused Tester"],
                battlefield=[
                    {"name": "Mountain", "tapped": True},
                    {"name": "Forest", "tapped": True},
                ],
            ),
            resolve(),
            expect(stack=[], life=[22, 18], graveyard=[1, 0]),
        ],
    ),
    scenario(
        "companion",
        ["702.139a", "103.2b", "116.2g", "400.11a"],
        "Before the game, a player may reveal a card from their sideboard whose "
        "companion condition every card of their starting deck meets. Once in the "
        "game, while they could cast a sorcery, they may pay {3} to put it into their "
        "hand, a special action. A card whose condition is not met cannot be revealed.",
        [
            seat(
                ["Forest", "Forest", "Forest"],
                library=["Grizzly Bears", "Llanowar Elves", "Forest"],
                sideboard=["Lesson Companion", "Proud Companion"],
            ),
            seat(library=["Forest"]),
        ],
        [
            {
                "start": {
                    "choose": [chosen("Lesson Companion"), {"place": 0}, {"place": 0}]
                }
            },
            expect(
                hand=[3, 1],
                can=[may(0, activate="Lesson Companion")],
                cannot=[may(0, activate="Proud Companion")],
            ),
            begin("beginning_of_combat"),
            expect(cannot=[may(0, activate="Lesson Companion")]),
            begin("postcombat_main"),
            activate(0, "Lesson Companion"),
            expect(
                stack=[],
                hand=[4, 1],
                zones=[
                    held("Lesson Companion", "hand"),
                    held("Proud Companion", "sideboard"),
                ],
                battlefield=[{"name": "Forest", "count": 3, "tapped": True}],
            ),
        ],
    ),
    scenario(
        "keyword-replicate",
        ["702.56a", "702.56b"],
        "Replicate is an additional cost that may be paid any number of times. When "
        "the spell is cast, it is copied once for each time it was paid.",
        [seat(["Mountain"] * 4, ["Replicate Lesson"]), seat()],
        [
            cast(0, "Replicate Lesson", "yes", "yes"),
            expect(stack=["ability of Replicate Lesson", "Replicate Lesson"]),
            resolve(),
            expect(stack=["Replicate Lesson", "Replicate Lesson", "Replicate Lesson"]),
            resolve(times=3),
            expect(stack=[], life=[20, 17], graveyard=[1, 0]),
        ],
    ),
    scenario(
        "keyword-improvise",
        ["702.126a"],
        "Each artifact its controller taps while casting a spell with improvise pays "
        "for one generic mana.",
        [
            seat(
                ["Island", "Tester Relic", "Tester Relic", "Tester Relic"],
                ["Improvise Lesson"],
                library=["Island"] * 2,
            ),
            seat(),
        ],
        [
            cast(0, "Improvise Lesson"),
            expect(
                battlefield=[
                    {"name": "Tester Relic", "count": 3, "tapped": True},
                    {"name": "Island", "tapped": True},
                ]
            ),
            resolve(),
            expect(hand=[2, 0]),
        ],
    ),
    scenario(
        "keyword-megamorph",
        ["702.37b"],
        "Megamorph is morph, and a permanent turned face up for its megamorph cost "
        "gets a +1/+1 counter as it is turned face up.",
        [seat(["Forest"] * 5, ["Megamorph Adept"]), seat()],
        [
            cast(0, "Megamorph Adept", alternative="megamorph"),
            resolve(),
            expect(battlefield=[{**FACE_DOWN, "abilities": 0}]),
            turn_face_up(0, "Megamorph Adept"),
            expect(
                battlefield=[
                    {
                        "name": "Megamorph Adept",
                        "power": 4,
                        "toughness": 4,
                        "counters": {"+1/+1": 1},
                    }
                ]
            ),
        ],
    ),
    scenario(
        "manifest-dread",
        ["701.62a"],
        "To manifest dread is to look at the top two cards of the library, manifest "
        "one of them, and put the other into the graveyard.",
        [
            seat(
                ["Swamp", "Swamp", "Forest", "Forest"],
                ["Dread Lesson"],
                library=["Lightning Bolt", "Grizzly Bears", "Forest"],
            ),
            seat(),
        ],
        [
            cast(0, "Dread Lesson"),
            resolve(chosen("Grizzly Bears")),
            expect(
                library=[1, 0],
                graveyard=[2, 0],
                battlefield=[{**FACE_DOWN, "count": 1}],
                zones=[held("Lightning Bolt", "graveyard")],
                can=[{"player": 0, "turn_face_up": "Grizzly Bears"}],
            ),
        ],
    ),
    scenario(
        "convoke-and-delve-pay-no-colourless",
        ["702.51a", "702.66a", "107.4c"],
        "A creature tapped for convoke pays for generic mana or mana of its colour, "
        "and a card exiled for delve pays for generic mana; neither pays for a {C} "
        "symbol, which only colourless mana pays.",
        [
            seat(
                ["Grizzly Bears", "Grizzly Bears"],
                ["Colourless Convoke", "Colourless Delve", "Barren Tester"],
                graveyard=["Mountain", "Mountain"],
                library=["Forest"],
            ),
            seat(),
        ],
        [
            expect(
                cannot=[
                    may(0, cast="Colourless Convoke"),
                    may(0, cast="Colourless Delve"),
                ]
            ),
            play(0, "Barren Tester"),
            expect(
                can=[may(0, cast="Colourless Convoke"), may(0, cast="Colourless Delve")]
            ),
            cast(0, "Colourless Convoke"),
            expect(
                battlefield=[
                    {"name": "Barren Tester", "tapped": True},
                    {"name": "Grizzly Bears", "tapped": True},
                ]
            ),
            resolve(),
            expect(life=[22, 20], cannot=[may(0, cast="Colourless Delve")]),
        ],
    ),
    scenario(
        "suspend-haste-ends-with-control",
        ["702.62a"],
        "A creature cast with suspend has haste only until its owner loses control of "
        "it. Once another player has controlled it, it does not have haste again when "
        "control returns.",
        [
            seat(["Forest"], ["Suspended Wurm"], library=["Forest"] * 3),
            seat(["Mountain"] * 3, ["Threaten"], library=["Forest"] * 3),
        ],
        [
            activate(0, "Suspended Wurm"),
            turn(1),
            turn(0, until="precombat_main"),
            turn(1),
            turn(0, "yes", until="precombat_main"),
            expect(battlefield=[{"name": "Suspended Wurm", "keywords": ["haste"]}]),
            turn(1, until="precombat_main"),
            cast(1, "Threaten"),
            resolve(),
            expect(battlefield=[{"name": "Suspended Wurm", "controller": 1}]),
            end_turn(),
            expect(
                battlefield=[
                    {
                        "name": "Suspended Wurm",
                        "controller": 0,
                        "not_keywords": ["haste"],
                    }
                ]
            ),
        ],
    ),
    scenario(
        "triggered-mana-of-a-counted-amount",
        ["605.1b", "601.2g"],
        "Mana a triggered mana ability adds counts towards what its controller can "
        "pay, whatever amount it adds: a Forest whose tapping adds a further {G} for "
        "each creature its controller controls pays for a spell of four with three "
        "creatures out.",
        [
            seat(
                [
                    "Forest",
                    "Verdant Chorus",
                    {"card": "Llanowar Elves", "tapped": True},
                    {"card": "Llanowar Elves", "tapped": True},
                    {"card": "Llanowar Elves", "tapped": True},
                ],
                ["Echo Colossus"],
            ),
            seat(),
        ],
        [
            expect(can=[may(0, cast="Echo Colossus")]),
            cast(0, "Echo Colossus"),
            expect(pool=[0, 0], battlefield=[{"name": "Forest", "tapped": True}]),
            resolve(),
            expect(battlefield=[{"name": "Echo Colossus", "power": 4}]),
        ],
    ),
]
