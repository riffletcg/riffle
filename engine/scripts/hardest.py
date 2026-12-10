"""The hardest real cards and their interactions.

Each interaction is listed with the scenarios that check it or the primitive it waits
on.
"""

from coverage import needs
from helpers import (
    PLAYER,
    activate,
    attack,
    begin,
    card,
    cast,
    chosen,
    creature,
    expect,
    held,
    instant,
    kw,
    may,
    nth,
    resolve,
    scenario,
    seat,
    static,
    target,
    triggered,
    turn,
)

MANA_VALUE = {"mana_value": "it"}
# Karn Liberated's "nonAura permanent cards".
PERMANENT_CARDS = {
    "types": ["artifact", "battle", "creature", "enchantment", "land", "planeswalker"],
    "not": {"subtypes": ["aura"]},
}

# Sakashima of a Thousand Faces's abilities other than the one that copies.
THOUSAND_FACES = [kw("legend rule doesn't apply"), kw("partner")]

CARDS = [
    card(
        "enchantment",
        "Humility",
        "{2}{W}{W}",
        [
            static(
                {
                    "continuous": {
                        "affects": {"each": {"types": ["creature"]}},
                        "modify": [
                            "lose_all_abilities",
                            {"set_power_toughness": [1, 1]},
                        ],
                    }
                }
            )
        ],
    ),
    card(
        "enchantment",
        "Opalescence",
        "{2}{W}{W}",
        [
            static(
                {
                    "continuous": {
                        "affects": {
                            "each": {
                                "types": ["enchantment"],
                                "other": True,
                                "not": {"subtypes": ["aura"]},
                            }
                        },
                        "modify": [
                            {"add_types": ["creature"]},
                            {"set_power_toughness": [MANA_VALUE, MANA_VALUE]},
                        ],
                    }
                }
            )
        ],
    ),
    creature(
        "Worldgorger Dragon",
        "{3}{R}{R}{R}",
        6,
        6,
        kw("flying"),
        kw("trample"),
        triggered(
            {"moves": {"what": "this", "to": "battlefield"}},
            {
                "exile": {
                    "what": {"each": {"other": True, "controller": "you"}},
                    "link": "devoured",
                }
            },
        ),
        triggered(
            {"moves": {"what": "this", "from": "battlefield"}},
            {"return": {"what": {"linked": "devoured"}, "to": "battlefield"}},
        ),
        subtypes=("nightmare", "dragon"),
    ),
    card(
        "artifact",
        "Mindslaver",
        "{6}",
        [
            {
                "kind": "activated",
                "cost": {"mana": "{4}", "tap": True, "sacrifice": "this"},
                "targets": [PLAYER],
                "effects": [{"control_turn": {"who": {"target": 0}}}],
            }
        ],
        type="Legendary Artifact",
        supertypes=["legendary"],
    ),
    creature(
        "Panglacial Wurm",
        "{5}{G}{G}",
        9,
        5,
        kw("trample"),
        static("cast_while_searching", zone="library"),
        subtypes=("wurm",),
    ),
    card(
        "enchantment",
        "Animate Dead",
        "{1}{B}",
        [
            {
                "kind": "enchant",
                "target": {"objects": {"zone": "graveyard", "types": ["creature"]}},
            },
            triggered(
                {"moves": {"what": "this", "to": "battlefield"}},
                {
                    "return": {
                        "what": "attached",
                        "to": "battlefield",
                        "under_your_control": True,
                        "attach": True,
                    }
                },
            ),
            triggered(
                {"moves": {"what": "this", "from": "battlefield"}},
                {"sacrifice_these": {"what": "attached"}},
            ),
            static(
                {
                    "continuous": {
                        "affects": "attached",
                        "modify": [{"add_power_toughness": [-1, 0]}],
                    }
                }
            ),
        ],
        type="Enchantment — Aura",
        subtypes=["aura"],
    ),
    instant(
        "Teferi's Protection",
        "{2}{W}",
        [],
        [
            {
                "continuous": {
                    "affects": "you",
                    "modify": [
                        "life_cant_change",
                        {"gain": [kw("protection", filter={})]},
                    ],
                    "duration": "until_your_next_turn",
                }
            },
            {"phase_out": {"what": {"each": {"controller": "you"}}}},
            {"exile": {"what": "this"}},
        ],
    ),
    card(
        "enchantment",
        "Curse of Death's Hold",
        "{3}{B}{B}",
        [
            {"kind": "enchant", "target": {"players": True}},
            static(
                {
                    "continuous": {
                        "affects": {
                            "each": {"types": ["creature"], "controller": "attached"}
                        },
                        "modify": [{"add_power_toughness": [-1, -1]}],
                    }
                }
            ),
        ],
        type="Enchantment — Aura Curse",
        subtypes=["aura", "curse"],
    ),
    card(
        "planeswalker",
        "Karn Liberated",
        "{7}",
        [
            {
                "kind": "activated",
                "cost": {"loyalty": 4},
                "targets": [PLAYER],
                "effects": [
                    {
                        "exile": {
                            "what": {
                                "chosen_by": {
                                    "who": {"target": 0},
                                    "filter": {"zone": "hand", "controller": "you"},
                                }
                            },
                            "link": "karn",
                        }
                    }
                ],
            },
            {
                "kind": "activated",
                "cost": {"loyalty": -3},
                "targets": [{"objects": {}}],
                "effects": [{"exile": {"what": {"target": 0}, "link": "karn"}}],
            },
            {
                "kind": "activated",
                "cost": {"loyalty": -14},
                "effects": [{"restart": {"keep": "karn", "enter": PERMANENT_CARDS}}],
            },
        ],
        type="Legendary Planeswalker — Karn",
        supertypes=["legendary"],
        subtypes=["karn"],
        loyalty=6,
    ),
    creature(
        "Sakashima the Impostor",
        "{2}{U}{U}",
        3,
        1,
        static(
            {
                "replacement": {
                    "event": {"move": {"what": "this", "to": "battlefield"}},
                    "with": {
                        "copy_of": {
                            "filter": {"types": ["creature"]},
                            "except": [
                                {"name": "Sakashima the Impostor"},
                                {"add_supertypes": ["legendary"]},
                                {
                                    "gain": [
                                        {
                                            "kind": "activated",
                                            "cost": {"mana": "{2}{U}{U}"},
                                            "effects": [
                                                {
                                                    "delayed": {
                                                        "when": {
                                                            "begins": {"step": "end"}
                                                        },
                                                        "effects": [
                                                            {
                                                                "return": {
                                                                    "what": "this",
                                                                    "to": "hand",
                                                                }
                                                            }
                                                        ],
                                                    }
                                                }
                                            ],
                                        }
                                    ]
                                },
                            ],
                        }
                    },
                }
            }
        ),
        subtypes=("human", "rogue"),
        type="Legendary Creature — Human Rogue",
        supertypes=["legendary"],
    ),
    creature(
        "Sakashima of a Thousand Faces",
        "{3}{U}",
        3,
        1,
        static(
            {
                "replacement": {
                    "event": {"move": {"what": "this", "to": "battlefield"}},
                    "with": {
                        "copy_of": {
                            "filter": {
                                "types": ["creature"],
                                "controller": "you",
                                "other": True,
                            },
                            "except": [{"gain": THOUSAND_FACES}],
                        }
                    },
                }
            }
        ),
        *THOUSAND_FACES,
        subtypes=("human", "rogue"),
        type="Legendary Creature — Human Rogue",
        supertypes=["legendary"],
    ),
    creature(
        "Rograkh, Son of Rohgahh",
        "{0}",
        0,
        1,
        kw("first strike"),
        kw("menace"),
        kw("trample"),
        kw("partner"),
        subtypes=("dwarf", "berserker"),
        type="Legendary Creature — Dwarf Berserker",
        supertypes=["legendary"],
    ),
    creature(
        "Painter's Servant",
        "{2}",
        1,
        3,
        static(
            {
                "replacement": {
                    "event": {"move": {"what": "this", "to": "battlefield"}},
                    "with": "choose_colour",
                }
            }
        ),
        static(
            {
                "continuous": {
                    "affects": {"each": {"anywhere": True}},
                    "modify": ["add_chosen_colour"],
                }
            }
        ),
        subtypes=("scarecrow",),
        type="Artifact Creature — Scarecrow",
        types=["artifact", "creature"],
    ),
]

DRAGON_SIDE = seat(["Mountain"] * 6 + ["Grizzly Bears"], ["Worldgorger Dragon"])
RUIN_SIDE = seat(["Swamp", "Swamp"], ["Plain Ruin"])


def layered(first, second, size, about):
    """Write a scenario: one of Humility and Opalescence in play, the other cast."""
    humility = {
        "name": "Humility",
        "types": ["enchantment", "creature"],
        "abilities": 0,
    }
    return scenario(
        f"{first.lower()}-then-{second.lower()}",
        ["613.1d", "613.1f", "613.4b", "613.6", "613.7"],
        about,
        [
            seat([first, "Grizzly Bears", "Llanowar Elves", *["Plains"] * 4], [second]),
            seat(),
        ],
        [
            cast(0, second),
            resolve(),
            expect(
                battlefield=[
                    {**humility, "power": size, "toughness": size},
                    {"name": "Opalescence", "types": ["enchantment"], "abilities": 1},
                    {"name": "Grizzly Bears", "power": 1, "toughness": 1},
                    {
                        "name": "Llanowar Elves",
                        "power": 1,
                        "toughness": 1,
                        "abilities": 0,
                    },
                ]
            ),
        ],
    )


SCENARIOS = [
    layered(
        "Humility",
        "Opalescence",
        4,
        "Opalescence makes Humility a creature in the type layer, so Humility's own "
        "effect takes Humility's ability away in the ability layer and still sets "
        "power and toughness, since an effect that has begun to apply goes on. Both "
        "set base power and toughness, so the later one wins: Opalescence came second, "
        "and Humility is a 4/4 with no abilities while every other creature is a 1/1 "
        "with none.",
    ),
    layered(
        "Opalescence",
        "Humility",
        1,
        "The same two enchantments the other way round: Humility came second, so its "
        "base power and toughness are set after Opalescence's, and Humility is a 1/1 "
        "creature with no abilities. Opalescence is no creature, as it animates only "
        "the other enchantments, and keeps its ability.",
    ),
    scenario(
        "worldgorger-dragon-returns-what-it-exiled",
        ["603.6a", "603.10a", "607.2a", "400.7"],
        "Worldgorger Dragon exiles every other permanent its controller controls as it "
        "enters, and when it leaves, the second ability returns the cards the first "
        "exiled. They come back as new objects, untapped: the lands tapped to cast the "
        "Dragon can be tapped again.",
        [DRAGON_SIDE, RUIN_SIDE],
        [
            cast(0, "Worldgorger Dragon"),
            resolve(),
            expect(
                stack=["ability of Worldgorger Dragon"],
                battlefield=[{"name": "Mountain", "count": 6, "tapped": True}],
            ),
            resolve(),
            expect(
                absent=["Mountain", "Grizzly Bears"],
                zones=[held("Grizzly Bears", "exile")],
                battlefield=[{"name": "Swamp", "count": 2, "controller": 1}],
            ),
            cast(1, "Plain Ruin"),
            resolve(),
            expect(
                stack=["ability of Worldgorger Dragon"],
                zones=[held("Worldgorger Dragon", "graveyard")],
            ),
            resolve(),
            expect(
                stack=[],
                battlefield=[
                    {"name": "Mountain", "count": 6, "tapped": False, "controller": 0},
                    {"name": "Grizzly Bears", "controller": 0},
                ],
            ),
        ],
    ),
    scenario(
        "worldgorger-dragon-leaves-first",
        ["603.3b", "607.2a", "113.7a"],
        "When Worldgorger Dragon is destroyed before its enters ability resolves, its "
        "leaves ability goes on the stack above it and resolves first, with nothing "
        "exiled to return. The enters ability then resolves without its source and "
        "exiles the other permanents for good.",
        [DRAGON_SIDE, RUIN_SIDE],
        [
            cast(0, "Worldgorger Dragon"),
            resolve(),
            cast(1, "Plain Ruin", target("Worldgorger Dragon")),
            resolve(),
            expect(
                stack=["ability of Worldgorger Dragon", "ability of Worldgorger Dragon"]
            ),
            resolve(times=2),
            expect(
                stack=[],
                absent=["Mountain", "Grizzly Bears", "Worldgorger Dragon"],
                zones=[
                    held("Grizzly Bears", "exile"),
                    held("Worldgorger Dragon", "graveyard"),
                ],
            ),
        ],
    ),
    scenario(
        "mindslaver-controls-the-next-turn",
        ["724.1", "724.3", "724.4", "724.5"],
        "Mindslaver's controller controls the targeted player during that player's "
        "next turn: the player is still the active player, but every decision of "
        "theirs is made by the controller, who sees their hand. The control begins "
        "with the turn and ends with it; the turn after is the player's own.",
        [
            seat(["Mindslaver", *["Island"] * 4], library=["Island"] * 3),
            seat(["Forest"], ["Grizzly Bears"], library=["Forest"] * 3),
        ],
        [
            activate(0, "Mindslaver", target("player 1")),
            resolve(),
            expect(
                zones=[held("Mindslaver", "graveyard")], deciding=0, hands=[[0], [1]]
            ),
            turn(1, until="precombat_main"),
            expect(active=1, deciding=0, hands=[[0, 1], [1]]),
            turn(0, until="upkeep"),
            expect(active=0, deciding=0, hands=[[0], [1]]),
            turn(1, until="upkeep"),
            expect(active=1, deciding=1, hands=[[0], [1]]),
        ],
    ),
    scenario(
        "panglacial-wurm-cast-while-searching",
        ["601.2", "608.2", "701.23", "701.24"],
        "While its owner searches their library, Panglacial Wurm may be cast from it, "
        "in the middle of the searching spell's resolution. It is cast as any spell "
        "is, its cost paid, and it resolves after the spell that searched.",
        [
            seat(
                ["Forest"] * 8, ["Search Lesson"], library=["Panglacial Wurm", "Forest"]
            ),
            seat(),
        ],
        [
            cast(0, "Search Lesson"),
            resolve(chosen("Forest"), "yes"),
            expect(
                stack=["Panglacial Wurm"], zones=[held("Search Lesson", "graveyard")]
            ),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Panglacial Wurm", "power": 9},
                    {"name": "Forest", "count": 9},
                ]
            ),
        ],
    ),
    scenario(
        "animate-dead-returns-a-creature",
        ["303.4a", "702.5a", "704.5m"],
        "Animate Dead enchants a creature card in a graveyard, where it stays attached "
        "until its ability returns the card. The card returns under Animate Dead's "
        "controller's control, and Animate Dead is attached to the creature it became, "
        "which gets -1/-0.",
        [seat(["Swamp", "Swamp"], ["Animate Dead"]), seat(graveyard=["Grizzly Bears"])],
        [
            cast(0, "Animate Dead"),
            resolve(),
            expect(
                stack=["ability of Animate Dead"],
                battlefield=[{"name": "Animate Dead", "attached_to": "Grizzly Bears"}],
            ),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Grizzly Bears",
                        "controller": 0,
                        "power": 1,
                        "toughness": 2,
                    },
                    {"name": "Animate Dead", "attached_to": "Grizzly Bears"},
                ]
            ),
        ],
    ),
    scenario(
        "worldgorger-dragon-and-animate-dead-loop",
        ["104.4b", "303.4f", "603.10a"],
        "Animate Dead returns Worldgorger Dragon, the Dragon exiles Animate Dead and "
        "the lands, the Dragon is sacrificed and returns them, and Animate Dead, "
        "entering without being cast, enchants the Dragon's card again. With no other "
        "creature card to choose, no player can stop the loop, and the game is a draw.",
        [seat(["Swamp", "Swamp"], ["Animate Dead"], ["Worldgorger Dragon"]), seat()],
        [
            cast(0, "Animate Dead"),
            {"pass": {}},
            expect(drawn=True),
        ],
    ),
    scenario(
        "animate-dead-breaks-the-loop",
        ["303.4f", "603.10a"],
        "The same loop ends when Animate Dead, entering without being cast, is put on "
        "another creature card: it returns that creature, and the Dragon stays in the "
        "graveyard.",
        [
            seat(
                ["Swamp", "Swamp"],
                ["Animate Dead"],
                ["Worldgorger Dragon", "Grizzly Bears"],
            ),
            seat(),
        ],
        [
            cast(0, "Animate Dead", target("Worldgorger Dragon")),
            {"pass": {"choose": [chosen("Grizzly Bears")]}},
            expect(
                drawn=False,
                stack=[],
                battlefield=[
                    {"name": "Grizzly Bears", "controller": 0, "power": 1},
                    {"name": "Animate Dead", "attached_to": "Grizzly Bears"},
                    {"name": "Swamp", "count": 2, "tapped": False},
                ],
                zones=[held("Worldgorger Dragon", "graveyard")],
            ),
        ],
    ),
    scenario(
        "teferis-protection",
        ["119.7", "119.8", "702.16e", "702.16j", "702.26b"],
        "Until its caster's next turn, their life total can't change and they have "
        "protection from everything: life they would lose is not lost, and damage to "
        "them is prevented. Their permanents phase out, and the spell exiles itself. "
        "With their next turn it all ends.",
        [
            seat(
                ["Plains"] * 3 + ["Llanowar Elves"],
                ["Teferi's Protection"],
                library=["Plains"] * 3,
            ),
            seat(
                ["Mountain"] * 3 + ["Grizzly Bears"],
                ["Replicate Lesson", "Lightning Bolt"],
                library=["Mountain"] * 3,
            ),
        ],
        [
            cast(0, "Teferi's Protection"),
            resolve(),
            expect(
                absent=["Llanowar Elves", "Plains"],
                phased_out=["Llanowar Elves", "Plains"],
                zones=[held("Teferi's Protection", "exile")],
            ),
            turn(1, until="precombat_main"),
            cast(1, "Replicate Lesson", "no"),
            resolve(times=2),
            expect(life=[20, 20]),
            begin("declare_attackers", attack("Grizzly Bears", "player 0")),
            begin("declare_blockers"),
            begin("combat_damage"),
            expect(life=[20, 20]),
            turn(0, until="upkeep"),
            expect(
                battlefield=[{"name": "Llanowar Elves"}, {"name": "Plains", "count": 3}]
            ),
            cast(1, "Lightning Bolt", target("player 0")),
            resolve(),
            expect(life=[17, 20]),
        ],
    ),
    scenario(
        "teferis-protection-against-targets",
        ["702.16b", "702.16j"],
        "A player with protection from everything can't be the target of an opponent's "
        "spell: Lightning Bolt may target its caster, and not the protected player.",
        [
            seat(["Plains"] * 3, ["Teferi's Protection"]),
            seat(["Mountain"], ["Lightning Bolt"], library=["Mountain"]),
        ],
        [
            cast(0, "Teferi's Protection"),
            resolve(),
            turn(1, until="precombat_main"),
            expect(
                can=[may(1, cast="Lightning Bolt", target="player 1")],
                cannot=[may(1, cast="Lightning Bolt", target="player 0")],
            ),
        ],
    ),
    scenario(
        "curse-enchants-a-player",
        ["303.4a", "303.4b", "702.5a"],
        "A Curse is an Aura whose enchant ability names players: cast with a player as "
        "its target, it enchants that player, and its ability reads what the enchanted "
        "player controls.",
        [
            seat(["Swamp"] * 5, ["Curse of Death's Hold"]),
            seat(["Grizzly Bears", "Llanowar Elves"]),
        ],
        [
            cast(0, "Curse of Death's Hold", target("player 1")),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Curse of Death's Hold", "attached_to": "player 1"},
                    {"name": "Grizzly Bears", "power": 1, "toughness": 1},
                ],
                zones=[held("Llanowar Elves", "graveyard")],
            ),
        ],
    ),
    scenario(
        "teferis-protection-against-curses",
        ["303.4c", "702.16c", "702.16j"],
        "Protection from everything stops Auras from enchanting the player: a Curse "
        "already on them is put into its owner's graveyard, and another can't be cast "
        "with them as its target.",
        [
            seat(["Plains"] * 3 + ["Grizzly Bears"], ["Teferi's Protection"]),
            seat(
                ["Swamp"] * 5
                + [{"card": "Curse of Death's Hold", "attached_to": "player 0"}],
                ["Curse of Death's Hold"],
                library=["Swamp"],
            ),
        ],
        [
            expect(battlefield=[{"name": "Grizzly Bears", "power": 1, "toughness": 1}]),
            cast(0, "Teferi's Protection"),
            resolve(),
            expect(
                absent=["Curse of Death's Hold"],
                zones=[held("Curse of Death's Hold", "graveyard")],
            ),
            turn(1, until="precombat_main"),
            expect(
                can=[may(1, cast="Curse of Death's Hold", target="player 1")],
                cannot=[may(1, cast="Curse of Death's Hold", target="player 0")],
            ),
        ],
    ),
    scenario(
        "karn-liberated-restarts-the-game",
        ["728.1", "728.1a", "728.4", "728.5", "103.8a", "606.3"],
        "Karn's first ability has the target player choose the card of their hand to "
        "exile, its second exiles a permanent, and its last restarts the game. The new "
        "game deals each player's cards afresh, Karn's controller going first, and "
        "once the hands are kept the non-Aura permanent cards Karn exiled are put onto "
        "the battlefield under that player's control. An Aura card Karn exiled stays "
        "in exile, out of the new game.",
        [
            seat(
                [{"card": "Karn Liberated", "counters": {"loyalty": 17}}],
                library=["Mountain"] * 8,
            ),
            seat(["Grizzly Bears"], ["Animate Dead"], library=["Forest"] * 8, life=7),
        ],
        [
            nth(activate(0, "Karn Liberated", target("Grizzly Bears")), 1),
            resolve(),
            expect(zones=[held("Grizzly Bears", "exile")]),
            turn(1, until="upkeep"),
            turn(0, until="precombat_main"),
            activate(0, "Karn Liberated", target("player 1")),
            resolve(),
            expect(zones=[held("Animate Dead", "exile")]),
            turn(1, until="upkeep"),
            turn(0, until="precombat_main"),
            nth(activate(0, "Karn Liberated"), 2),
            resolve(),
            {"restart": {"choose": [{"place": 0}, {"place": 0}]}},
            expect(
                active=0,
                life=[20, 20],
                hand=[7, 7],
                battlefield=[{"name": "Grizzly Bears", "controller": 0}],
                absent=["Karn Liberated", "Animate Dead"],
                zones=[held("Animate Dead", "exile")],
            ),
        ],
    ),
    scenario(
        "sakashima-keeps-its-own-name",
        ["707.2", "707.9b"],
        "Sakashima enters as a copy of a creature except that its name is its own, it "
        "is legendary, and it has an ability to return to its owner's hand: those "
        "exceptions are part of what it copies.",
        [seat(["Island"] * 4, ["Sakashima the Impostor"]), seat(["Grizzly Bears"])],
        [
            cast(0, "Sakashima the Impostor"),
            resolve(chosen("Grizzly Bears")),
            expect(
                battlefield=[
                    {
                        "name": "Sakashima the Impostor",
                        "power": 2,
                        "toughness": 2,
                        "supertypes": ["legendary"],
                        "subtypes": ["bear"],
                        "abilities": 1,
                    }
                ]
            ),
        ],
    ),
    scenario(
        "sakashima-copies-meet-the-legend-rule",
        ["707.9b", "704.5j"],
        "Two Sakashimas, each a copy of a different creature, share the name each copy "
        "keeps of its own and are legendary: the legend rule has their controller keep "
        "one.",
        [
            seat(["Island"] * 8, ["Sakashima the Impostor", "Sakashima the Impostor"]),
            seat(["Grizzly Bears", "Llanowar Elves"]),
        ],
        [
            cast(0, "Sakashima the Impostor"),
            resolve(chosen("Grizzly Bears")),
            cast(0, "Sakashima the Impostor"),
            resolve(chosen("Llanowar Elves"), {"place": 0}),
            expect(
                battlefield=[{"name": "Sakashima the Impostor", "count": 1}],
                zones=[held("Sakashima the Impostor", "graveyard")],
            ),
        ],
    ),
    scenario(
        "sakashima-of-a-thousand-faces-turns-off-the-legend-rule",
        ["704.5j", "707.9a"],
        "Sakashima of a Thousand Faces enters as a copy of a legendary creature its "
        "controller controls, keeping its own abilities: the legend rule does not "
        "apply to that player's permanents, so both copies of the legend stay.",
        [
            seat(
                ["Island"] * 4 + ["Rograkh, Son of Rohgahh"],
                ["Sakashima of a Thousand Faces"],
            ),
            seat(),
        ],
        [
            cast(0, "Sakashima of a Thousand Faces"),
            resolve(chosen("Rograkh, Son of Rohgahh")),
            expect(
                battlefield=[
                    {"name": "Rograkh, Son of Rohgahh", "controller": 0, "count": 2},
                    {
                        "name": "Rograkh, Son of Rohgahh",
                        "count": 1,
                        "power": 0,
                        "keywords": ["legend rule doesn't apply", "partner"],
                    },
                ],
                absent=["Sakashima of a Thousand Faces"],
            ),
        ],
    ),
    scenario(
        "sakashima-of-a-thousand-faces-copy-keeps-partner",
        ["707.9a", "702.124h"],
        "Sakashima of a Thousand Faces enters as a copy of a creature that is not "
        "legendary: the copy has partner and Sakashima's other abilities, which are "
        "part of what it copies.",
        [
            seat(["Island"] * 4 + ["Grizzly Bears"], ["Sakashima of a Thousand Faces"]),
            seat(),
        ],
        [
            cast(0, "Sakashima of a Thousand Faces"),
            resolve(chosen("Grizzly Bears")),
            expect(
                battlefield=[
                    {"name": "Grizzly Bears", "controller": 0, "count": 2},
                    {
                        "name": "Grizzly Bears",
                        "count": 1,
                        "keywords": ["legend rule doesn't apply", "partner"],
                    },
                ],
                absent=["Sakashima of a Thousand Faces"],
            ),
        ],
    ),
    scenario(
        "painters-servant-colours-every-card",
        ["105.3", "613.1e", "614.1c", "614.12a"],
        "As Painter's Servant enters, its controller chooses a colour, and every card "
        "in every zone, every spell, and every permanent is that colour as well as its "
        "own.",
        [
            seat(
                ["Mountain", "Mountain"],
                ["Painter's Servant", "Grizzly Bears"],
                ["Lightning Bolt"],
                ["Forest"],
            ),
            seat(["Grizzly Bears"]),
        ],
        [
            cast(0, "Painter's Servant"),
            resolve({"colour": "U"}),
            expect(
                battlefield=[
                    {"name": "Painter's Servant", "colours": ["blue"]},
                    {"name": "Grizzly Bears", "colours": ["green", "blue"]},
                ],
                zones=[
                    held("Lightning Bolt", "graveyard", colours=["red", "blue"]),
                    held("Grizzly Bears", "hand", colours=["green", "blue"]),
                    held("Forest", "library", colours=["blue"]),
                ],
            ),
        ],
    ),
]


def hard(card_name, interaction, scenarios=(), rules=(), primitive=None):
    """Write one hard interaction.

    Give it the scenarios that check it, or the rules and primitive it waits on.
    """
    return {
        "card": card_name,
        "interaction": interaction,
        "scenarios": list(scenarios),
        "rules": list(rules),
        "primitive": primitive,
    }


# The design's list of the hardest cards; the owner decides the final one.
HARDEST = [
    hard(
        "Humility with Opalescence",
        "Opalescence makes Humility a creature, so Humility's effect reaches Humility "
        "itself and goes on applying after it takes Humility's ability away; both set "
        "base power and toughness, so the one that entered last decides Humility's "
        "size.",
        ["humility-then-opalescence", "opalescence-then-humility"],
    ),
    hard(
        "Mindslaver",
        "Its controller makes every decision the targeted player would make during "
        "that player's next turn, seeing what that player sees.",
        ["mindslaver-controls-the-next-turn"],
    ),
    hard(
        "Panglacial Wurm",
        "It may be cast from the library while its owner searches it, in the middle of "
        "the searching spell's resolution and before the shuffle that ends it; it "
        "resolves after that spell.",
        ["panglacial-wurm-cast-while-searching"],
    ),
    hard(
        "Worldgorger Dragon",
        "What it exiles as it enters returns as new, untapped objects when it leaves; "
        "destroyed before its enters ability resolves, it returns nothing and the "
        "exile is for good.",
        [
            "worldgorger-dragon-returns-what-it-exiled",
            "worldgorger-dragon-leaves-first",
        ],
    ),
    hard(
        "Worldgorger Dragon with Animate Dead",
        "Animate Dead returns the Dragon, the Dragon exiles Animate Dead, the Dragon "
        "is sacrificed, and Animate Dead returns to enchant a creature card in a "
        "graveyard: a loop that goes on until a player breaks it, as by having Animate "
        "Dead enchant another creature card, and that is a draw when no player can.",
        [
            "animate-dead-returns-a-creature",
            "worldgorger-dragon-and-animate-dead-loop",
            "animate-dead-breaks-the-loop",
        ],
    ),
    hard(
        "Teferi's Protection",
        "Until its caster's next turn their life total can't change and they have "
        "protection from everything, so no opponent's spell targets them and no Aura "
        "enchants them, and every permanent they control phases out, with what is "
        "attached to it.",
        [
            "teferis-protection",
            "teferis-protection-against-targets",
            "teferis-protection-against-curses",
        ],
    ),
    hard(
        "Karn Liberated",
        "Its last loyalty ability restarts the game, and the non-Aura permanent cards "
        "exiled with Karn are put onto the battlefield under its controller's control "
        "once the new game begins; its first makes a target player choose a card of "
        "their hand to exile.",
        ["karn-liberated-restarts-the-game"],
    ),
    hard(
        "Sakashima the Impostor",
        "It enters as a copy of a creature except that its name is its own, it is "
        "legendary, and it has an ability to return to its owner's hand; the "
        "exceptions are part of what a copy of it copies, so the legend rule sees the "
        "name.",
        ["sakashima-keeps-its-own-name", "sakashima-copies-meet-the-legend-rule"],
    ),
    hard(
        "Sakashima of a Thousand Faces",
        "It enters as a copy of another creature its controller controls except that "
        "it keeps its own abilities: partner, so a copy can be a commander's partner, "
        "and that the legend rule does not apply to its controller's permanents, so it "
        "can copy a legend.",
        [
            "sakashima-of-a-thousand-faces-turns-off-the-legend-rule",
            "sakashima-of-a-thousand-faces-copy-keeps-partner",
        ],
    ),
    hard(
        "Painter's Servant",
        "As it enters its controller chooses a colour, and every card in every zone, "
        "every spell, and every permanent is that colour too, so a card that cares "
        "about one colour sees all.",
        ["painters-servant-colours-every-card"],
    ),
]


def table(scenarios):
    """Write the README's table of the hardest cards.

    Each built one cites its scenarios' rules.
    """
    cited = {one["name"]: one["rules"] for one in scenarios}
    lines = [
        "#### The hardest cards",
        "",
        "Real cards whose rules are among the hardest to play right, each hard "
        "interaction a row. It is built and tested when its scenarios pass, and not "
        "built when the engine lacks a primitive, which the last column names.",
        "",
        "| Card | The hard interaction | Rules | Status | Scenarios, or why it is not "
        "built |",
        "| --- | --- | --- | --- | --- |",
    ]
    for row in HARDEST:
        missing = sorted(set(row["scenarios"]) - set(cited))
        if missing:
            raise SystemExit(
                f"{row['card']} names scenarios that do not exist: {missing}"
            )
        if row["scenarios"]:
            rules = dict.fromkeys(
                rule for name in row["scenarios"] for rule in cited[name]
            )
            mark, why = (
                "built and tested",
                ", ".join(f"`{name}`" for name in row["scenarios"]),
            )
        else:
            rules, mark, why = row["rules"], "not built", needs(row["primitive"])
        lines.append(
            f"| {row['card']} | {row['interaction']} | {', '.join(rules)} | {mark} | "
            f"{why} |"
        )
    return "\n".join(lines)
