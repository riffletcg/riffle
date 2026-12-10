"""Keyword actions and abilities that hide, swap, end, or restrict.

They are revealing, exchanging, ending the turn, voting, phasing, block requirements,
epic, splice, haunt, banding, and the older keywords built on them.
"""

from functools import partial

from helpers import (
    CREATURE,
    PLAYER,
    YOUR_CREATURE,
    activate,
    assign,
    attack,
    begin,
    cast,
    chosen,
    creature,
    expect,
    held,
    instant,
    kw,
    may,
    resolve,
    scenario,
    seat,
    sorcery,
    target,
    triggered,
    turn,
)

tester = partial(creature, subtypes=("tester",))
THEIR_CREATURE = {"objects": {"types": ["creature"], "controller": "opponent"}}
TOP = {"top": "you"}


def number(value):
    """Answer a choice of a number, such as a vote or a choice among options."""
    return {"number": value}


def arcane(name, cost, targets, effects, *abilities):
    """Make an instant — Arcane."""
    return {
        **instant(name, cost, targets, effects, *abilities),
        "type": "Instant — Arcane",
        "subtypes": ["arcane"],
    }


CARDS = [
    sorcery(
        "Telling Glimpse",
        "{U}",
        [],
        [
            {
                "reveal": {
                    "what": TOP,
                    "then": [
                        {
                            "if": {
                                "condition": {
                                    "matches": {
                                        "what": "it",
                                        "filter": {"types": ["land"]},
                                    }
                                },
                                "then": [{"return": {"what": "it", "to": "hand"}}],
                            }
                        }
                    ],
                }
            }
        ],
    ),
    sorcery(
        "Life Trade",
        "{W}",
        [PLAYER],
        [{"exchange": {"one": "you", "other": {"target": 0}, "of": "life"}}],
    ),
    sorcery(
        "Switched Loyalty",
        "{U}",
        [YOUR_CREATURE, THEIR_CREATURE],
        [{"exchange": {"one": {"target": 0}, "other": {"target": 1}, "of": "control"}}],
    ),
    instant("Time Halt", "{U}", [], [{"end_turn": {}}]),
    sorcery(
        "Council Ballot",
        "{W}",
        [],
        [
            {
                "vote": {
                    "options": {
                        "cards": [{"draw": {}}],
                        "life": [{"gain_life": {"amount": 2}}],
                    }
                }
            }
        ],
    ),
    tester("Phasing Tester", "{1}{U}", 2, 2, kw("phasing")),
    instant("Phase Step", "{U}", [CREATURE], [{"phase_out": {"what": {"target": 0}}}]),
    tester("Provoke Tester", "{1}{R}", 2, 2, kw("provoke")),
    sorcery(
        "Epic Ember",
        "{R}",
        [],
        [{"damage": {"amount": 1, "to": "opponents"}}, {"epic": {}}],
    ),
    arcane(
        "Arcane Spark",
        "{R}",
        [{"players": True}],
        [{"damage": {"amount": 2, "to": {"target": 0}}}],
    ),
    arcane(
        "Spliced Insight",
        "{1}{U}",
        [],
        [{"draw": {}}],
        {"kind": "splice", "onto": {"subtypes": ["arcane"]}, "cost": {"mana": "{U}"}},
    ),
    tester(
        "Haunt Tester",
        "{1}{B}",
        1,
        1,
        kw("haunt"),
        triggered(
            {"moves": {"what": "haunted", "from": "battlefield", "to": "graveyard"}},
            {"lose_life": {"who": "opponents", "amount": 2}},
            zone="exile",
        ),
    ),
    tester("Banding Tester", "{W}", 1, 1, kw("banding")),
    tester("Giant Tester", "{3}{G}", 4, 4),
    sorcery(
        "Beholding Study",
        "{G}",
        [],
        [{"draw": {}}],
        {
            "kind": "additional_cost",
            "name": "behold",
            "cost": {"behold": {"types": ["creature"]}},
        },
    ),
    sorcery(
        "Fateseal Glance",
        "{U}",
        [PLAYER],
        [{"scry": {"count": 2, "of": {"target": 0}}}],
    ),
    sorcery("Clashing Study", "{U}", [], [{"clash": {"won": [{"draw": {}}]}}]),
    sorcery(
        "Detaining Order",
        "{W}",
        [THEIR_CREATURE],
        [
            {
                "continuous": {
                    "affects": {"target": 0},
                    "modify": [
                        {
                            "gain": [
                                kw("can't attack"),
                                kw("can't block"),
                                kw("can't activate"),
                            ]
                        }
                    ],
                    "duration": "until_your_next_turn",
                }
            }
        ],
    ),
    tester(
        "Monstrous Tester",
        "{1}{G}",
        2,
        2,
        kw("monstrosity", cost={"mana": "{G}"}, amount=2),
    ),
    tester(
        "Exert Tester",
        "{2}{R}",
        3,
        3,
        triggered(
            {"attacks": {"what": "this"}},
            {
                "may": {
                    "effects": [
                        {"mark": {"what": "this", "mark": "exerted"}},
                        {
                            "continuous": {
                                "affects": "this",
                                "modify": [{"add_power_toughness": [2, 0]}],
                            }
                        },
                    ]
                }
            },
        ),
    ),
    sorcery(
        "Study Session",
        "{U}",
        [],
        [
            {
                "one_of": {
                    "options": [
                        [
                            {
                                "return": {
                                    "what": {
                                        "choose": {
                                            "zone": "sideboard",
                                            "owner": "you",
                                            "subtypes": ["lesson"],
                                        }
                                    },
                                    "to": "hand",
                                }
                            }
                        ],
                        [{"discard": {"who": "you", "then": [{"draw": {}}]}}],
                        [],
                    ]
                }
            }
        ],
    ),
    {
        **sorcery("Lesson Card", "{U}", [], [{"draw": {}}]),
        "type": "Sorcery — Lesson",
        "subtypes": ["lesson"],
    },
    tester(
        "Conniving Tester",
        "{1}{U}",
        1,
        1,
        triggered(
            {"moves": {"what": "this", "to": "battlefield"}},
            {"draw": {}},
            {
                "discard": {
                    "who": "you",
                    "then": [
                        {
                            "if": {
                                "condition": {
                                    "matches": {
                                        "what": "it",
                                        "filter": {"not_types": ["land"]},
                                    }
                                },
                                "then": [
                                    {
                                        "put_counters": {
                                            "what": "this",
                                            "counter": "+1/+1",
                                        }
                                    }
                                ],
                            }
                        }
                    ],
                }
            },
        ),
    ),
    sorcery(
        "Incubation Rite",
        "{G}",
        [],
        [
            {
                "create_tokens": {
                    "token": {
                        "name": "Incubator",
                        "types": ["artifact"],
                        "subtypes": ["incubator"],
                        "abilities": [
                            {
                                "kind": "activated",
                                "cost": {"mana": "{2}"},
                                "effects": [{"transform": {"what": "this"}}],
                            }
                        ],
                        "back": {
                            "name": "Phyrexian Token",
                            "types": ["artifact", "creature"],
                            "subtypes": ["phyrexian"],
                            "power": 0,
                            "toughness": 0,
                        },
                    },
                    "counters": {"+1/+1": 3},
                }
            }
        ],
    ),
    sorcery(
        "Evidence Study",
        "{B}",
        [],
        [
            {"draw": {}},
            {"if": {"condition": {"cast_with": "evidence"}, "then": [{"draw": {}}]}},
        ],
        {
            "kind": "additional_cost",
            "name": "evidence",
            "cost": {"exile": {"mana_value": 4, "filter": {"zone": "graveyard"}}},
            "optional": True,
        },
    ),
    tester(
        "Enduring Tester",
        "{1}{W}",
        1,
        1,
        triggered(
            {"moves": {"what": "this", "to": "battlefield"}},
            {
                "one_of": {
                    "options": [
                        [
                            {
                                "put_counters": {
                                    "what": "this",
                                    "counter": "+1/+1",
                                    "count": 2,
                                }
                            }
                        ],
                        [
                            {
                                "create_tokens": {
                                    "token": {
                                        "name": "Spirit",
                                        "colours": ["white"],
                                        "types": ["creature"],
                                        "subtypes": ["spirit"],
                                        "power": 2,
                                        "toughness": 2,
                                    }
                                }
                            }
                        ],
                    ]
                }
            },
        ),
    ),
    tester("Amplify Tester", "{1}{G}", 1, 1, kw("amplify")),
    {
        **sorcery("Forecast Tester", "{2}{W}", [], [{"gain_life": {"amount": 4}}]),
        "abilities": [
            {"kind": "spell", "effects": [{"gain_life": {"amount": 4}}]},
            {
                "kind": "activated",
                "zone": "hand",
                "cost": {"mana": "{W}"},
                "condition": {"all": ["your_turn", {"step": "upkeep"}]},
                "effects": [{"reveal": {"what": "this"}}, {"gain_life": {"amount": 2}}],
            },
        ],
    },
    sorcery(
        "Ripple Tester",
        "{R}",
        [],
        [{"lose_life": {"who": "opponents", "amount": 1}}],
        kw("ripple", amount=4),
    ),
    dict(
        name="Swapping Aura",
        type="Enchantment — Aura",
        cost="{W}",
        types=["enchantment"],
        subtypes=["aura"],
        abilities=[
            {"kind": "enchant", "target": CREATURE},
            kw("aura swap", cost={"mana": "{W}"}),
        ],
    ),
    tester(
        "Hideaway Tester",
        "{1}{G}",
        1,
        1,
        kw("hideaway", amount=2),
        {
            "kind": "activated",
            "cost": {"mana": "{G}"},
            "effects": [{"cast_free": {"what": {"linked": "hideaway"}}}],
        },
    ),
    tester("Ninja Tester", "{2}{U}", 3, 3, kw("ninjutsu", cost={"mana": "{U}"})),
    tester("Frenzy Tester", "{R}", 1, 1, kw("frenzy", amount=2)),
    sorcery(
        "Gravestorm Tester",
        "{B}",
        [],
        [{"lose_life": {"who": "opponents", "amount": 1}}],
        kw("gravestorm"),
    ),
    tester("Echo Tester", "{1}{G}", 3, 3, kw("echo", cost={"mana": "{1}{G}"})),
    tester("Dash Tester", "{2}{R}", 2, 2, kw("dash", cost={"mana": "{R}"})),
    tester("Blitz Tester", "{2}{B}", 2, 2, kw("blitz", cost={"mana": "{B}"})),
    sorcery(
        "Called Coin",
        "{R}",
        [],
        [
            {
                "flip": {
                    "call": True,
                    "won": [{"lose_life": {"who": "opponents", "amount": 1}}],
                }
            }
        ],
    ),
    tester(
        "Flip Watcher",
        "{1}{R}",
        1,
        1,
        triggered({"flips": {"who": "you", "won": True}}, {"gain_life": {"amount": 2}}),
        triggered(
            {"flips": {"who": "you", "won": False}}, {"gain_life": {"amount": 1}}
        ),
    ),
    {
        "name": "Naming Ward",
        "type": "Artifact",
        "cost": "{2}",
        "types": ["artifact"],
        "abilities": [
            triggered(
                {"moves": {"what": "this", "to": "battlefield"}}, {"name_card": {}}
            ),
            {
                "kind": "static",
                "effect": {"cost_increase": {"spells": {"named": True}, "mana": "{2}"}},
            },
        ],
    },
    sorcery(
        "Split Recall",
        "{B}",
        [
            {
                "objects": {
                    "zone": "graveyard",
                    "owner": "you",
                    "name": "Fire Tester // Ice Tester",
                }
            }
        ],
        [{"return": {"what": {"target": 0}, "to": "hand"}}],
    ),
    sorcery(
        "Half Recall",
        "{B}",
        [{"objects": {"zone": "graveyard", "owner": "you", "name": "Fire Tester"}}],
        [{"return": {"what": {"target": 0}, "to": "hand"}}],
    ),
]

SCENARIOS = [
    scenario(
        "reveal-top-card",
        ["701.20a", "701.20b"],
        "A revealed card stays where it is, known to every player, until it leaves or "
        "its library is shuffled. An effect may then act on what it revealed: a land "
        "would be put into the hand.",
        [
            seat(["Island"], ["Telling Glimpse"], library=["Grizzly Bears", "Forest"]),
            seat(),
        ],
        [
            cast(0, "Telling Glimpse"),
            resolve(),
            expect(revealed=["Grizzly Bears"], library=[2, 0], hand=[0, 0]),
        ],
    ),
    scenario(
        "exchange-life-and-control",
        ["701.12a", "701.12b", "701.12c"],
        "Two players exchange life totals, each gaining or losing the difference; two "
        "creatures exchange controllers. When one of the two is gone the exchange does "
        "not happen at all.",
        [
            seat(
                ["Plains", "Island", "Grizzly Bears"],
                ["Life Trade", "Switched Loyalty"],
                life=10,
            ),
            seat(["Giant Tester"]),
        ],
        [
            cast(0, "Life Trade", target("player 1")),
            resolve(),
            expect(life=[20, 10]),
            cast(0, "Switched Loyalty"),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Grizzly Bears", "controller": 1},
                    {"name": "Giant Tester", "controller": 0},
                ]
            ),
        ],
    ),
    scenario(
        "end-the-turn",
        ["725.1", "725.2", "725.3"],
        "Ending the turn exiles every object on the stack, the spell that ended it "
        "among them, and goes on to the cleanup step. The next turn is played in full.",
        [
            seat(["Forest", "Forest", "Island"], ["Grizzly Bears", "Time Halt"]),
            seat(library=["Forest"]),
        ],
        [
            cast(0, "Grizzly Bears"),
            cast(0, "Time Halt"),
            resolve(),
            expect(
                stack=[],
                zones=[held("Grizzly Bears", "exile"), held("Time Halt", "exile")],
            ),
            turn(1),
            expect(hand=[0, 1]),
        ],
    ),
    scenario(
        "vote",
        ["701.38a", "701.38d"],
        "Each player in turn order, the caster first, votes for one of the options, "
        "and each vote does its option's effect once.",
        [seat(["Plains"], ["Council Ballot"], library=["Forest"]), seat()],
        [
            cast(0, "Council Ballot"),
            resolve(number(1), number(0)),
            expect(life=[22, 20], hand=[1, 0]),
        ],
    ),
    scenario(
        "phasing",
        ["702.26a", "702.26b", "702.26d", "702.26e"],
        "As its controller's untap step begins, a permanent with phasing phases out, "
        "and one that phased out phases in. While phased out it is treated as though "
        "it does not exist: damage to each creature passes it by. An effect may phase "
        "a creature out too.",
        [
            seat(
                ["Phasing Tester", "Island"],
                ["Phase Step"],
                library=["Forest", "Forest"],
            ),
            seat(
                ["Mountain", "Mountain", "Mountain", "Grizzly Bears"],
                ["Sweep Lesson"],
                library=["Forest"],
            ),
        ],
        [
            cast(0, "Phase Step", target("Grizzly Bears")),
            resolve(),
            expect(absent=["Grizzly Bears"], phased_out=["Grizzly Bears"]),
            turn(1, until="precombat_main"),
            expect(battlefield=[{"name": "Grizzly Bears"}]),
            turn(0, until="upkeep"),
            expect(absent=["Phasing Tester"], phased_out=["Phasing Tester"]),
        ],
    ),
    scenario(
        "provoke",
        ["702.39a", "509.1c"],
        "As a creature with provoke attacks, its controller may untap a creature the "
        "defending player controls, which then blocks it if able.",
        [
            seat(["Provoke Tester"]),
            seat([{"card": "Grizzly Bears", "tapped": True}]),
        ],
        [
            begin(
                "declare_attackers", attack("Provoke Tester"), target("Grizzly Bears")
            ),
            resolve("yes"),
            expect(battlefield=[{"name": "Grizzly Bears", "tapped": False}]),
            begin("declare_blockers"),
            expect(battlefield=[{"name": "Grizzly Bears", "blocking": True}]),
        ],
    ),
    scenario(
        "epic",
        ["702.50a"],
        "A spell with epic bars its controller from casting spells for the rest of the "
        "game, and a copy of it is put on the stack at the beginning of each of their "
        "upkeeps.",
        [
            seat(
                ["Mountain", "Mountain"],
                ["Epic Ember", "Lightning Bolt"],
                library=["Forest", "Forest"],
            ),
            seat(library=["Forest"]),
        ],
        [
            cast(0, "Epic Ember"),
            resolve(),
            expect(life=[20, 19], cannot=[may(0, cast="Lightning Bolt")]),
            turn(1),
            turn(0, until="draw"),
            expect(life=[20, 18], cannot=[may(0, cast="Lightning Bolt")]),
        ],
    ),
    scenario(
        "splice",
        ["702.47a", "702.47b"],
        "As an Arcane spell is cast, its controller may reveal a card with splice onto "
        "Arcane from their hand and pay its splice cost; the spell does the spliced "
        "card's effects after its own, and the card stays in the hand.",
        [
            seat(
                ["Mountain", "Island"],
                ["Arcane Spark", "Spliced Insight"],
                library=["Forest"],
            ),
            seat(),
        ],
        [
            cast(0, "Arcane Spark", "yes", target("player 1")),
            resolve(),
            expect(life=[20, 18], hand=[2, 0]),
        ],
    ),
    scenario(
        "haunt",
        ["702.55a", "702.55c"],
        "When a creature with haunt dies, it is exiled haunting a creature, and its "
        "ability triggers when the haunted creature dies.",
        [
            seat(
                ["Haunt Tester", "Mountain", "Mountain"],
                ["Lightning Bolt", "Lightning Bolt"],
            ),
            seat(["Grizzly Bears"]),
        ],
        [
            cast(0, "Lightning Bolt", target("Haunt Tester")),
            resolve(),
            expect(stack=["ability of Haunt Tester"]),
            resolve(),
            expect(zones=[held("Haunt Tester", "exile")]),
            cast(0, "Lightning Bolt", target("Grizzly Bears")),
            resolve(),
            resolve(),
            expect(life=[20, 18]),
        ],
    ),
    scenario(
        "banding",
        ["702.22a", "702.22c", "702.22h", "702.22k"],
        "Attackers may form a band with a creature with banding. A creature that "
        "blocks one of the band blocks it all, and the attacking player divides its "
        "combat damage among the band.",
        [seat(["Banding Tester", "Grizzly Bears"]), seat(["Giant Tester"])],
        [
            begin(
                "declare_attackers",
                attack("Banding Tester"),
                attack("Grizzly Bears"),
                chosen("Grizzly Bears"),
            ),
            begin(
                "declare_blockers",
                {"block": {"creature": "Giant Tester", "blocks": "Banding Tester"}},
            ),
            expect(
                battlefield=[
                    {"name": "Banding Tester", "attacking": True},
                    {"name": "Grizzly Bears", "attacking": True},
                ]
            ),
            begin("combat_damage", assign("Giant Tester", "Banding Tester", 0)),
            expect(
                battlefield=[
                    {"name": "Banding Tester", "damage": 0},
                    {"name": "Giant Tester", "damage": 3},
                ],
                absent=["Grizzly Bears"],
            ),
        ],
    ),
    scenario(
        "behold",
        ["701.4a", "701.4b"],
        "To behold a creature is to choose one its controller has on the battlefield "
        "or to reveal one from their hand. A card revealed this way stays in the hand, "
        "known to every player.",
        [
            seat(["Forest"], ["Beholding Study", "Giant Tester"], library=["Island"]),
            seat(),
        ],
        [
            cast(0, "Beholding Study"),
            expect(revealed=["Giant Tester"]),
            resolve(),
            expect(hand=[2, 0]),
        ],
    ),
    scenario(
        "fateseal",
        ["701.29a"],
        "To fateseal 2 is to look at the top two cards of an opponent's library and "
        "put any of them on the bottom, the rest on top in any order.",
        [
            seat(["Island"], ["Fateseal Glance"]),
            seat(library=["Giant Tester", "Grizzly Bears", "Forest"]),
        ],
        [
            cast(0, "Fateseal Glance", target("player 1")),
            resolve("yes", "no"),
            expect(
                zones=[
                    held("Grizzly Bears", "library", place=0),
                    held("Giant Tester", "library", place=2),
                ]
            ),
        ],
    ),
    scenario(
        "clash",
        ["701.30a", "701.30b", "701.30c"],
        "To clash, a player and an opponent each reveal the top card of their library "
        "and may put it on the bottom; the player wins if their card's mana value is "
        "higher.",
        [
            seat(["Island"], ["Clashing Study"], library=["Giant Tester", "Forest"]),
            seat(library=["Grizzly Bears", "Forest"]),
        ],
        [
            cast(0, "Clashing Study"),
            resolve("no", "no"),
            expect(
                hand=[1, 0],
                zones=[held("Giant Tester", "hand")],
                revealed=["Grizzly Bears"],
            ),
        ],
    ),
    scenario(
        "detain",
        ["701.35a"],
        "A detained permanent can't attack or block, and its activated abilities can't "
        "be activated, until the next turn of the player who detained it.",
        [seat(["Plains"], ["Detaining Order"]), seat(["Prodigal Pyromancer"])],
        [
            expect(can=[may(1, activate="Prodigal Pyromancer")]),
            cast(0, "Detaining Order"),
            resolve(),
            expect(cannot=[may(1, activate="Prodigal Pyromancer")]),
            turn(1, until="beginning_of_combat"),
            expect(cannot_attack=["Prodigal Pyromancer"]),
        ],
    ),
    scenario(
        "monstrosity",
        ["701.37a", "701.37b"],
        "Monstrosity 2 puts two +1/+1 counters on a permanent that isn't monstrous and "
        "makes it monstrous; once monstrous, it does nothing more.",
        [seat(["Monstrous Tester", "Forest", "Forest"]), seat()],
        [
            activate(0, "Monstrous Tester"),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Monstrous Tester", "power": 4, "counters": {"+1/+1": 2}}
                ]
            ),
            activate(0, "Monstrous Tester"),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Monstrous Tester", "power": 4, "counters": {"+1/+1": 2}}
                ]
            ),
        ],
    ),
    scenario(
        "exert",
        ["701.43a", "701.43b"],
        "A creature exerted as it attacks does not untap during its controller's next "
        "untap step, and untaps as usual in the one after.",
        [
            seat(["Exert Tester"], library=["Forest", "Forest", "Forest"]),
            seat(library=["Forest", "Forest"]),
        ],
        [
            begin("declare_attackers", attack("Exert Tester")),
            resolve("yes"),
            expect(battlefield=[{"name": "Exert Tester", "power": 5, "tapped": True}]),
            turn(1),
            turn(0, until="upkeep"),
            expect(battlefield=[{"name": "Exert Tester", "tapped": True}]),
            turn(1),
            turn(0, until="upkeep"),
            expect(battlefield=[{"name": "Exert Tester", "tapped": False}]),
        ],
    ),
    scenario(
        "learn",
        ["701.48a", "400.11a"],
        "To learn is to reveal a Lesson card from outside the game and put it into the "
        "hand, or to discard a card to draw a card, or to do nothing.",
        [seat(["Island"], ["Study Session"], sideboard=["Lesson Card"]), seat()],
        [
            cast(0, "Study Session"),
            resolve(number(0)),
            expect(zones=[held("Lesson Card", "hand")], hand=[1, 0]),
        ],
    ),
    scenario(
        "connive",
        ["701.50a", "701.50c"],
        "To connive is to draw a card, then discard a card; if a nonland card is "
        "discarded, the creature that connived gets a +1/+1 counter.",
        [
            seat(
                ["Island", "Island"], ["Conniving Tester"], library=["Lightning Bolt"]
            ),
            seat(),
        ],
        [
            cast(0, "Conniving Tester"),
            resolve(times=2),
            expect(
                battlefield=[{"name": "Conniving Tester", "counters": {"+1/+1": 1}}],
                zones=[held("Lightning Bolt", "graveyard")],
            ),
        ],
    ),
    scenario(
        "incubate",
        ["701.53a", "701.53b"],
        "To incubate 3 is to create an Incubator token with three +1/+1 counters; for "
        "{2} it transforms into a 0/0 Phyrexian artifact creature, which keeps the "
        "counters.",
        [seat(["Forest", "Forest", "Forest"], ["Incubation Rite"]), seat()],
        [
            cast(0, "Incubation Rite"),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Incubator", "counters": {"+1/+1": 3}, "token": True}
                ]
            ),
            activate(0, "Incubator"),
            resolve(),
            expect(
                battlefield=[{"name": "Phyrexian Token", "power": 3, "toughness": 3}]
            ),
        ],
    ),
    scenario(
        "collect-evidence",
        ["701.59a"],
        "To collect evidence 4 is to exile cards from one's graveyard with a total "
        "mana value of 4 or more; a spell that did so does more.",
        [
            seat(
                ["Swamp"],
                ["Evidence Study"],
                graveyard=["Giant Tester"],
                library=["Forest", "Forest"],
            ),
            seat(),
        ],
        [
            cast(0, "Evidence Study", "yes"),
            resolve(),
            expect(zones=[held("Giant Tester", "exile")], hand=[2, 0]),
        ],
    ),
    scenario(
        "endure",
        ["701.63a"],
        "A permanent that endures 2 gets two +1/+1 counters, or its controller creates "
        "a 2/2 white Spirit token instead.",
        [seat(["Plains", "Plains"], ["Enduring Tester"]), seat()],
        [
            cast(0, "Enduring Tester"),
            resolve(),
            resolve(number(0)),
            expect(
                battlefield=[{"name": "Enduring Tester", "counters": {"+1/+1": 2}}],
                absent=["Spirit"],
            ),
        ],
    ),
    scenario(
        "amplify",
        ["702.38a"],
        "A creature with amplify 1 enters with a +1/+1 counter for each card revealed "
        "from the hand that shares a creature type with it.",
        [
            seat(
                ["Forest", "Forest"],
                ["Amplify Tester", "Giant Tester", "Grizzly Bears"],
            ),
            seat(),
        ],
        [
            cast(0, "Amplify Tester"),
            resolve(),
            expect(battlefield=[{"name": "Amplify Tester", "counters": {"+1/+1": 1}}]),
        ],
    ),
    scenario(
        "forecast",
        ["702.57a", "702.57b"],
        "A forecast ability is activated from the hand, revealing the card, and only "
        "during its owner's upkeep.",
        [seat(["Plains"], ["Forecast Tester"], library=["Forest"]), seat()],
        [
            expect(cannot=[may(0, activate="Forecast Tester")]),
            turn(0, until="upkeep"),
            activate(0, "Forecast Tester"),
            resolve(),
            expect(
                life=[22, 20],
                zones=[held("Forecast Tester", "hand")],
                revealed=["Forecast Tester"],
            ),
        ],
    ),
    scenario(
        "ripple",
        ["702.60a"],
        "As a spell with ripple 4 is cast, its controller may reveal the top four "
        "cards of the library and cast any with the same name without paying their "
        "mana cost; the rest go to the bottom.",
        [
            seat(
                ["Mountain"],
                ["Ripple Tester"],
                library=["Ripple Tester", "Forest", "Island"],
            ),
            seat(),
        ],
        [
            cast(0, "Ripple Tester"),
            resolve("yes", "yes"),
            resolve("no"),
            resolve(times=2),
            expect(life=[20, 18], library=[2, 0]),
        ],
    ),
    scenario(
        "aura-swap",
        ["702.65a", "701.12a"],
        "Aura swap exchanges the Aura on the battlefield with an Aura card in its "
        "controller's hand.",
        [
            seat(
                [
                    "Grizzly Bears",
                    {"card": "Swapping Aura", "attached_to": "Grizzly Bears"},
                    "Plains",
                ],
                ["Legion Banner"],
            ),
            seat(),
        ],
        [
            activate(0, "Swapping Aura"),
            resolve(),
            expect(
                zones=[held("Swapping Aura", "hand")],
                battlefield=[{"name": "Legion Banner", "attached_to": "Grizzly Bears"}],
            ),
        ],
    ),
    scenario(
        "hideaway",
        ["702.75a"],
        "As a permanent with hideaway 2 enters, its controller looks at the top two "
        "cards, exiles one face down, and puts the rest on the bottom; its other "
        "ability may later cast that card.",
        [
            seat(
                ["Forest", "Forest", "Forest"],
                ["Hideaway Tester"],
                library=["Grizzly Bears", "Island"],
            ),
            seat(),
        ],
        [
            cast(0, "Hideaway Tester"),
            resolve(),
            resolve(chosen("Grizzly Bears")),
            expect(zones=[held("Grizzly Bears", "exile")]),
            activate(0, "Hideaway Tester"),
            resolve(),
            resolve(),
            expect(battlefield=[{"name": "Grizzly Bears"}]),
        ],
    ),
    scenario(
        "ninjutsu",
        ["702.49a", "702.49c"],
        "Once blockers are declared, a player may pay a ninjutsu cost and return an "
        "unblocked attacker to the hand, putting the ninja onto the battlefield tapped "
        "and attacking.",
        [seat(["Grizzly Bears", "Island"], ["Ninja Tester"]), seat()],
        [
            begin("declare_attackers", attack("Grizzly Bears")),
            expect(cannot=[may(0, activate="Ninja Tester")]),
            begin("declare_blockers"),
            activate(0, "Ninja Tester"),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Ninja Tester", "tapped": True, "attacking": True}
                ],
                zones=[held("Grizzly Bears", "hand")],
            ),
            begin("combat_damage"),
            expect(life=[20, 17]),
        ],
    ),
    scenario(
        "frenzy",
        ["702.68a"],
        "Whenever a creature with frenzy 2 attacks and isn't blocked, it gets +2/+0 "
        "until the end of the turn.",
        [seat(["Frenzy Tester"]), seat()],
        [
            begin("declare_attackers", attack("Frenzy Tester")),
            begin("declare_blockers"),
            resolve(),
            begin("combat_damage"),
            expect(life=[20, 17]),
        ],
    ),
    scenario(
        "gravestorm",
        ["702.69a"],
        "As a spell with gravestorm is cast, it is copied once for each permanent put "
        "into a graveyard from the battlefield this turn.",
        [
            seat(
                ["Grizzly Bears", "Mountain", "Swamp"],
                ["Lightning Bolt", "Gravestorm Tester"],
            ),
            seat(),
        ],
        [
            cast(0, "Lightning Bolt", target("Grizzly Bears")),
            resolve(),
            cast(0, "Gravestorm Tester"),
            resolve(times=3),
            expect(life=[20, 18], stack=[]),
        ],
    ),
    scenario(
        "echo",
        ["702.30a"],
        "At the beginning of its controller's upkeep, a permanent with echo that came "
        "under their control since their last upkeep is sacrificed unless they pay its "
        "echo cost; after that it asks no more.",
        [
            seat(["Echo Tester", "Forest", "Forest"], library=["Forest", "Forest"]),
            seat(library=["Forest"]),
        ],
        [
            turn(0, "yes", until="draw"),
            expect(
                battlefield=[
                    {"name": "Echo Tester"},
                    {"name": "Forest", "count": 2, "tapped": True},
                ]
            ),
            turn(1),
            turn(0, until="draw"),
            expect(stack=[], battlefield=[{"name": "Echo Tester"}]),
        ],
    ),
    scenario(
        "dash",
        ["702.109a"],
        "A creature cast for its dash cost has haste, and returns to its owner's hand "
        "at the beginning of the next end step.",
        [seat(["Mountain"], ["Dash Tester"]), seat()],
        [
            cast(0, "Dash Tester", alternative="dash"),
            resolve(times=2),
            expect(
                battlefield=[{"name": "Dash Tester", "keywords": ["haste"]}],
                can_attack=["Dash Tester"],
            ),
            begin("end"),
            resolve(),
            expect(zones=[held("Dash Tester", "hand")]),
        ],
    ),
    scenario(
        "blitz",
        ["702.152a"],
        'A creature cast for its blitz cost has haste and "when this dies, draw '
        'a card," and is '
        "sacrificed at the beginning of the next end step.",
        [seat(["Swamp"], ["Blitz Tester"], library=["Forest"]), seat()],
        [
            cast(0, "Blitz Tester", alternative="blitz"),
            resolve(times=2),
            expect(battlefield=[{"name": "Blitz Tester", "keywords": ["haste"]}]),
            begin("end"),
            resolve(),
            resolve(),
            expect(zones=[held("Blitz Tester", "graveyard")], hand=[1, 0]),
        ],
    ),
    scenario(
        "coin-flip-triggers",
        ["705.2", "705.3"],
        "A player who calls a coin flip wins it when the call is right. Abilities that "
        "watch the player win a flip, or lose one, trigger on that flip.",
        [seat(["Mountain", "Flip Watcher"], ["Called Coin"]), seat()],
        [
            cast(0, "Called Coin"),
            resolve(number(0)),
            resolve(),
            expect(life=[22, 19], stack=[]),
        ],
    ),
    scenario(
        "choose-a-card-name",
        ["201.3"],
        "A player who chooses a card name chooses the name of a card, which the "
        "permanent keeps: spells of that name then cost {2} more, so the opponent's "
        "last mana no longer casts one.",
        [
            seat(["Plains", "Plains"], ["Naming Ward"]),
            seat(["Mountain"], ["Lightning Bolt"]),
        ],
        [
            expect(can=[may(1, cast="Lightning Bolt")]),
            cast(0, "Naming Ward"),
            resolve(),
            resolve(number(0)),
            expect(cannot=[may(1, cast="Lightning Bolt")]),
        ],
    ),
    scenario(
        "split-card-name",
        ["709.4", "709.4a"],
        "Outside the stack a split card has the combined name of its two halves, and "
        "each half's name too: an effect looking for the whole name finds it, as one "
        "looking for a half's does.",
        [
            seat(["Swamp"], ["Split Recall", "Half Recall"], graveyard=["Fire Tester"]),
            seat(),
        ],
        [
            expect(can=[may(0, cast="Half Recall"), may(0, cast="Split Recall")]),
            cast(0, "Split Recall"),
            resolve(),
            expect(zones=[held("Fire Tester", "hand")]),
        ],
    ),
]
