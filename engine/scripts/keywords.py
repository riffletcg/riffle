"""Keyword abilities of rule 702 and keyword actions of rule 701, most printed first."""

from functools import partial

from helpers import (
    ANY_TARGET,
    CREATURE,
    PLAYER,
    YOUR_CREATURE,
    activate,
    attack,
    begin,
    block,
    cast,
    chosen,
    creature,
    end_turn,
    expect,
    held,
    instant,
    kw,
    may,
    pair,
    pump,
    resolve,
    scenario,
    seat,
    sorcery,
    static,
    target,
)

adept = partial(creature, subtypes=("adept",))

DIES = {"moves": {"what": "this", "from": "battlefield", "to": "graveyard"}}
ENTERS = {"moves": {"what": "this", "to": "battlefield"}}
SPELL = {
    "objects": {
        "zone": "stack",
        "types": [
            "artifact",
            "battle",
            "creature",
            "enchantment",
            "instant",
            "planeswalker",
            "sorcery",
        ],
    }
}
THEIR_CREATURE = {"objects": {"types": ["creature"], "controller": "opponent"}}
RECRUIT = {
    "name": "Recruit",
    "colours": ["white"],
    "types": ["creature"],
    "subtypes": ["soldier"],
    "power": 1,
    "toughness": 1,
}
CLUE = {
    "name": "Clue",
    "types": ["artifact"],
    "subtypes": ["clue"],
    "abilities": [
        {
            "kind": "activated",
            "cost": {"mana": "{2}", "sacrifice": "this"},
            "effects": [{"draw": {}}],
        }
    ],
}
ORC_ARMY = {
    "name": "Orc Army",
    "colours": ["black"],
    "types": ["creature"],
    "subtypes": ["orc", "army"],
    "power": 0,
    "toughness": 0,
}


def counters(what, count=1, counter="+1/+1"):
    """Put counters on objects or give them to players."""
    return {"put_counters": {"what": what, "counter": counter, "count": count}}


LEAST_TOUGH = {
    "types": ["creature"],
    "controller": "you",
    "toughness": {
        "at_most": {
            "least": {
                "each": {"types": ["creature"], "controller": "you"},
                "value": {"toughness": "it"},
            }
        }
    },
}
TOP = {"top": "you"}
EXPLORE = [
    {
        "if": {
            "condition": {"matches": {"what": TOP, "filter": {"types": ["land"]}}},
            "then": [{"return": {"what": TOP, "to": "hand"}}],
            "otherwise": [
                counters("this"),
                {"may": {"effects": [{"return": {"what": TOP, "to": "graveyard"}}]}},
            ],
        }
    }
]

OTHER_CREATURE = {"objects": {"types": ["creature"], "other": True}, "optional": True}
CONVERTS = {
    "kind": "activated",
    "cost": {"mana": "{2}"},
    "effects": [{"transform": {"what": "this"}}],
}


def forage(effects):
    """Write "Forage: effects" as its two ways.

    Forage is to exile three cards from the graveyard or to sacrifice a Food.
    """
    costs = [
        {"exile": {"count": 3, "filter": {"zone": "graveyard"}}},
        {"sacrifice": {"choose": {"subtypes": ["food"]}}},
    ]
    return [{"kind": "activated", "cost": cost, "effects": effects} for cost in costs]


CARDS = [
    adept("Stout Adept", "{2}{G}", 3, 3),
    adept("Guard Adept", "{1}{G}", 0, 3),
    adept("Black Adept", "{B}", 1, 1),
    adept(
        "Artifact Adept",
        "{2}",
        1,
        1,
        types=["artifact", "creature"],
        type="Artifact Creature — Adept",
    ),
    dict(
        name="Adept Walker",
        type="Legendary Planeswalker — Adept",
        cost="{2}{W}",
        supertypes=["legendary"],
        types=["planeswalker"],
        subtypes=["adept"],
        loyalty=3,
    ),
    dict(
        name="Prodding Rod",
        type="Artifact",
        cost="{1}",
        types=["artifact"],
        abilities=[
            {
                "kind": "activated",
                "cost": {"tap": True},
                "targets": [CREATURE],
                "effects": [pump({"target": 0}, 1, 1)],
            }
        ],
    ),
    sorcery(
        "Sweep Lesson",
        "{2}{R}",
        [],
        [{"damage": {"amount": 2, "to": {"each": {"types": ["creature"]}}}}],
    ),
    sorcery("Growth Lesson", "{G}", [CREATURE], [counters({"target": 0})]),
    adept("Flash Adept", "{1}{G}", 2, 2, kw("flash")),
    adept("Hexproof Adept", "{1}{G}", 2, 2, kw("hexproof")),
    adept("Shroud Adept", "{1}{G}", 2, 2, kw("shroud")),
    adept("Cycling Adept", "{3}{G}", 3, 3, kw("cycling", cost={"mana": "{2}"})),
    adept(
        "Discard Adept",
        "{W}",
        1,
        1,
        {
            "kind": "triggered",
            "when": {"discards": {"who": "you"}},
            "effects": [{"gain_life": {"amount": 1}}],
        },
    ),
    adept(
        "Kicker Adept",
        "{1}{G}",
        2,
        2,
        kw("kicker", cost={"mana": "{2}"}),
        static(
            {
                "replacement": {
                    "event": {"move": {"what": "this", "to": "battlefield"}},
                    "with": {"counters": {"kind": "+1/+1", "count": 2}},
                }
            },
            condition={"cast_with": "kicker"},
        ),
    ),
    instant(
        "Kicker Lesson",
        "{R}",
        [ANY_TARGET],
        [
            {
                "if": {
                    "condition": {"cast_with": "kicker"},
                    "then": [{"damage": {"amount": 4, "to": {"target": 0}}}],
                    "otherwise": [{"damage": {"amount": 2, "to": {"target": 0}}}],
                }
            }
        ],
        kw("kicker", cost={"mana": "{2}"}),
    ),
    instant(
        "Flashback Lesson",
        "{1}{R}",
        [ANY_TARGET],
        [{"damage": {"amount": 2, "to": {"target": 0}}}],
        kw("flashback", cost={"mana": "{2}{R}"}),
    ),
    adept(
        "Swampwalk Adept",
        "{1}{B}",
        2,
        2,
        kw("landwalk", filter={"subtypes": ["swamp"]}),
    ),
    adept(
        "Forestwalk Adept",
        "{1}{G}",
        2,
        2,
        kw("landwalk", filter={"subtypes": ["forest"]}),
    ),
    adept("Fear Adept", "{1}{B}", 2, 2, kw("fear")),
    adept("Intimidate Adept", "{1}{R}", 2, 2, kw("intimidate")),
    adept("Shadow Adept", "{W}", 1, 1, kw("shadow")),
    adept("Horsemanship Adept", "{1}{W}", 2, 2, kw("horsemanship")),
    adept("Skulk Adept", "{1}{U}", 2, 2, kw("skulk")),
    adept("Prowess Adept", "{1}{R}", 1, 2, kw("prowess")),
    adept("Persist Adept", "{1}{G}", 2, 2, kw("persist")),
    adept("Undying Adept", "{G}", 1, 1, kw("undying")),
    adept("Exalted Adept", "{W}", 1, 1, kw("exalted")),
    adept("Annihilator Adept", "{6}", 4, 4, kw("annihilator", amount=2)),
    adept("Afterlife Adept", "{1}{W}", 2, 2, kw("afterlife", amount=2)),
    adept("Bushido Adept", "{1}{W}", 2, 2, kw("bushido", amount=2)),
    adept("Battle Cry Adept", "{1}{R}", 2, 2, kw("battle cry")),
    adept("Afflict Adept", "{1}{B}", 2, 2, kw("afflict", amount=3)),
    adept("Evolve Adept", "{G}", 1, 1, kw("evolve")),
    adept("Infect Adept", "{1}{G}", 2, 2, kw("infect")),
    adept("Wither Adept", "{1}{R}", 2, 2, kw("wither")),
    adept("Toxic Adept", "{G}", 1, 1, kw("toxic", amount=2)),
    adept("Poisonous Adept", "{G}", 1, 1, kw("poisonous", amount=3)),
    instant(
        "Counter Lesson", "{U}{U}", [SPELL], [{"counter": {"what": {"target": 0}}}]
    ),
    adept("Steadfast Adept", "{1}{G}", 2, 2, kw("can't be countered")),
    sorcery(
        "Token Lesson",
        "{1}{W}",
        [],
        [{"create_tokens": {"count": 2, "token": RECRUIT}}],
    ),
    instant(
        "Destroy Lesson", "{1}{B}", [CREATURE], [{"destroy": {"what": {"target": 0}}}]
    ),
    sorcery(
        "Discard Lesson",
        "{1}{B}",
        [PLAYER],
        [{"discard": {"who": {"target": 0}, "count": 2}}],
    ),
    instant(
        "Double Lesson",
        "{R}",
        [CREATURE],
        [
            {
                "continuous": {
                    "affects": {"target": 0},
                    "modify": [{"add_power_toughness": [{"power": {"target": 0}}, 0]}],
                }
            }
        ],
    ),
    instant("Exile Lesson", "{W}", [CREATURE], [{"exile": {"what": {"target": 0}}}]),
    sorcery(
        "Fight Lesson",
        "{G}",
        [YOUR_CREATURE, THEIR_CREATURE],
        [{"fight": {"one": {"target": 0}, "other": {"target": 1}}}],
    ),
    adept(
        "Fierce Adept",
        "{2}{G}",
        3,
        3,
        {
            "kind": "triggered",
            "when": ENTERS,
            "targets": [{**THEIR_CREATURE, "optional": True}],
            "effects": [{"fight": {"one": "this", "other": {"target": 0}}}],
        },
    ),
    instant("Clue Lesson", "{U}", [], [{"create_tokens": {"token": CLUE}}]),
    sorcery(
        "Mill Lesson", "{U}", [PLAYER], [{"mill": {"who": {"target": 0}, "count": 3}}]
    ),
    sorcery(
        "Edict Lesson",
        "{B}",
        [PLAYER],
        [{"sacrifice": {"who": {"target": 0}, "what": {"types": ["creature"]}}}],
    ),
    adept("Unbreakable Adept", "{3}", 2, 2, kw("indestructible")),
    sorcery("Scry Lesson", "{U}", [], [{"scry": {"count": 2}}, {"draw": {}}]),
    sorcery("Surveil Lesson", "{U}", [], [{"surveil": {"count": 2}}, {"draw": {}}]),
    sorcery(
        "Search Lesson",
        "{1}",
        [],
        [
            {
                "search": {
                    "filter": {"supertypes": ["basic"], "types": ["land"]},
                    "to": "battlefield",
                    "tapped": True,
                }
            }
        ],
    ),
    instant("Tap Lesson", "{W}", [CREATURE], [{"tap": {"what": {"target": 0}}}]),
    instant("Untap Lesson", "{U}", [CREATURE], [{"untap": {"what": {"target": 0}}}]),
    adept(
        "Watchful Adept",
        "{W}",
        1,
        1,
        {
            "kind": "triggered",
            "when": {
                "tapped": {
                    "what": {"each": {"types": ["creature"], "controller": "opponent"}}
                }
            },
            "effects": [{"gain_life": {"amount": 1}}],
        },
    ),
    sorcery(
        "Populate Lesson",
        "{G}",
        [],
        [
            {
                "copy_tokens": {
                    "of": {
                        "choose": {
                            "types": ["creature"],
                            "token": True,
                            "controller": "you",
                        }
                    }
                }
            }
        ],
    ),
    adept(
        "Adapt Adept",
        "{1}{G}",
        2,
        2,
        {
            "kind": "activated",
            "cost": {"mana": "{2}"},
            "effects": [
                {
                    "if": {
                        "condition": {
                            "counters": {"of": "this", "counter": "+1/+1", "at_most": 0}
                        },
                        "then": [counters("this", 2)],
                    }
                }
            ],
        },
    ),
    sorcery(
        "Amass Lesson",
        "{B}",
        [],
        [
            {
                "if": {
                    "condition": {
                        "not": {"controls": {"filter": {"subtypes": ["army"]}}}
                    },
                    "then": [{"create_tokens": {"token": ORC_ARMY}}],
                }
            },
            counters({"choose": {"subtypes": ["army"], "controller": "you"}}, 2),
        ],
    ),
    sorcery("Proliferate Lesson", "{1}{U}", [], [{"proliferate": {}}]),
    sorcery("Bolster Lesson", "{W}", [], [counters({"choose": LEAST_TOUGH}, 2)]),
    adept(
        "Explore Adept",
        "{1}{G}",
        2,
        2,
        {"kind": "triggered", "when": ENTERS, "effects": EXPLORE},
    ),
    instant(
        "Split Lesson",
        "{1}{R}",
        [ANY_TARGET],
        [{"damage": {"amount": 2, "to": {"target": 0}}}],
        kw("split second"),
    ),
    instant(
        "Buyback Lesson",
        "{R}",
        [ANY_TARGET],
        [{"damage": {"amount": 1, "to": {"target": 0}}}],
        kw("buyback", cost={"mana": "{3}"}),
    ),
    adept(
        "Evoke Adept",
        "{3}{W}",
        3,
        3,
        {
            "kind": "triggered",
            "when": ENTERS,
            "effects": [{"gain_life": {"amount": 3}}],
        },
        kw("evoke", cost={"mana": "{W}"}),
    ),
    dict(
        name="Entwine Lesson",
        type="Instant",
        cost="{1}{R}",
        types=["instant"],
        abilities=[
            {
                "kind": "spell",
                "modes": {
                    "all_with": "entwine",
                    "modes": [
                        {
                            "targets": [ANY_TARGET],
                            "effects": [{"damage": {"amount": 2, "to": {"target": 0}}}],
                        },
                        {"effects": [{"gain_life": {"amount": 2}}]},
                    ],
                },
            },
            kw("entwine", cost={"mana": "{2}"}),
        ],
    ),
    adept(
        "Affinity Adept",
        "{4}",
        2,
        2,
        kw("affinity", filter={"types": ["artifact"]}),
        types=["artifact", "creature"],
        type="Artifact Creature — Adept",
    ),
    adept("Fading Adept", "{2}{G}", 3, 3, kw("fading", amount=2)),
    adept(
        "Modular Adept",
        "{2}",
        0,
        0,
        kw("modular", amount=2),
        types=["artifact", "creature"],
        type="Artifact Creature — Adept",
    ),
    adept("Graft Adept", "{3}{G}", 0, 0, kw("graft", amount=2)),
    adept("Bloodthirst Adept", "{1}{R}", 2, 2, kw("bloodthirst", amount=2)),
    adept("Flanking Adept", "{1}{W}", 2, 2, kw("flanking")),
    adept("Rampage Adept", "{3}{G}", 3, 3, kw("rampage", amount=2)),
    adept("Dredge Adept", "{1}{B}", 1, 1, kw("dredge", amount=2)),
    adept("Vanishing Adept", "{1}{W}", 3, 3, kw("vanishing", amount=2)),
    adept(
        "Upkeep Adept", "{1}{G}", 4, 4, kw("cumulative upkeep", cost={"mana": "{1}"})
    ),
    dict(
        name="Crew Wagon",
        type="Artifact — Vehicle",
        cost="{2}",
        types=["artifact"],
        subtypes=["vehicle"],
        power=4,
        toughness=4,
        abilities=[kw("crew", amount=3)],
    ),
    instant(
        "Storm Lesson",
        "{1}{R}",
        [ANY_TARGET],
        [{"damage": {"amount": 1, "to": {"target": 0}}}],
        kw("storm"),
    ),
    sorcery(
        "Cascade Lesson", "{2}{R}", [], [{"gain_life": {"amount": 2}}], kw("cascade")
    ),
    sorcery(
        "Discovery Lesson", "{2}{G}", [], [{"cascade": {"most": 2, "or_hand": True}}]
    ),
    sorcery(
        "Rerun Lesson",
        "{1}{U}",
        [{"objects": {"zone": "graveyard", "types": ["instant"]}}],
        [{"cast_free": {"what": {"target": 0}}}],
    ),
    adept(
        "Changeling Adept", "{1}{U}", 2, 2, kw("changeling"), subtypes=("shapeshifter",)
    ),
    dict(
        name="Spirit Banner",
        type="Enchantment",
        cost="{1}{W}",
        types=["enchantment"],
        abilities=[
            static(
                pump({"each": {"types": ["creature"], "subtypes": ["spirit"]}}, 1, 1)
            )
        ],
    ),
    adept("Devoid Adept", "{1}{B}", 2, 1, kw("devoid"), subtypes=("eldrazi",)),
    adept(
        "Soulshift Adept",
        "{3}{B}",
        2,
        2,
        kw("soulshift", amount=3),
        subtypes=("spirit",),
    ),
    adept("Spirit Adept", "{1}{B}", 1, 1, subtypes=("spirit",)),
    adept("High Spirit", "{3}{B}{B}", 3, 3, subtypes=("spirit",)),
    instant(
        "Transmute Lesson",
        "{1}{U}",
        [],
        [{"draw": {}}],
        kw("transmute", cost={"mana": "{1}{U}{U}"}),
    ),
    adept(
        "Transfigure Adept",
        "{1}{B}{B}",
        3,
        3,
        kw("transfigure", cost={"mana": "{1}{B}{B}"}),
    ),
    sorcery(
        "Recover Lesson",
        "{1}{B}",
        [PLAYER],
        [{"lose_life": {"who": {"target": 0}, "amount": 2}}],
        kw("recover", cost={"mana": "{1}{B}"}),
    ),
    adept(
        "Reinforce Adept",
        "{2}{W}",
        2,
        2,
        kw("reinforce", amount=2, cost={"mana": "{1}{W}"}),
    ),
    adept("Absorb Adept", "{2}{W}", 2, 4, kw("absorb", amount=2)),
    sorcery(
        "Conspire Lesson",
        "{1}{R}",
        [ANY_TARGET],
        [{"damage": {"amount": 2, "to": {"target": 0}}}],
        kw("conspire"),
    ),
    adept(
        "Champion Adept", "{2}{W}", 4, 4, kw("champion", filter={"types": ["creature"]})
    ),
    adept(
        "Support Adept",
        "{2}{W}",
        2,
        2,
        {
            "kind": "triggered",
            "when": ENTERS,
            "targets": [OTHER_CREATURE, OTHER_CREATURE],
            "effects": [counters({"target": 0}), counters({"target": 1})],
        },
    ),
    instant(
        "Support Lesson",
        "{G}",
        [{**CREATURE, "optional": True}, {**CREATURE, "optional": True}],
        [counters({"target": 0}), counters({"target": 1})],
    ),
    instant(
        "Triple Lesson",
        "{R}",
        [CREATURE],
        [pump({"target": 0}, {"times": [{"power": {"target": 0}}, 2]}, 0)],
    ),
    adept(
        "Converting Adept",
        "{2}{R}",
        2,
        2,
        CONVERTS,
        types=["artifact", "creature"],
        type="Artifact Creature — Robot",
        subtypes=["robot"],
        back=dict(
            name="Converted Adept",
            colours=["red"],
            types=["artifact"],
            subtypes=["vehicle"],
            abilities=[CONVERTS],
        ),
    ),
    sorcery(
        "Suspect Lesson",
        "{1}{B}",
        [CREATURE],
        [
            {
                "continuous": {
                    "affects": {"target": 0},
                    "modify": [{"gain": [kw("menace"), kw("can't block")]}],
                    "duration": "forever",
                }
            }
        ],
    ),
    adept("Forage Adept", "{1}{G}", 2, 2, *forage([counters("this")])),
    dict(
        name="Food",
        type="Artifact — Food",
        cost="{1}",
        types=["artifact"],
        subtypes=["food"],
        abilities=[
            {
                "kind": "activated",
                "cost": {"mana": "{2}", "tap": True, "sacrifice": "this"},
                "effects": [{"gain_life": {"amount": 3}}],
            }
        ],
    ),
]

ROD_TAPS = may(0, activate="Prodding Rod")

SCENARIOS = [
    scenario(
        "keyword-flash",
        ["702.8a", "117.1a"],
        "A creature with flash may be cast whenever its controller could cast an "
        "instant: in an opponent's turn, and while a spell is on the stack. A creature "
        "without it may not.",
        [
            seat(["Forest", "Forest"], ["Flash Adept", "Grizzly Bears"]),
            seat(["Mountain"], ["Lightning Bolt"]),
        ],
        [
            expect(
                can=[may(0, cast="Flash Adept")], cannot=[may(0, cast="Grizzly Bears")]
            ),
            cast(1, "Lightning Bolt", target("player 0")),
            expect(
                can=[may(0, cast="Flash Adept")], cannot=[may(0, cast="Grizzly Bears")]
            ),
            cast(0, "Flash Adept"),
            expect(stack=["Flash Adept", "Lightning Bolt"]),
            resolve(),
            expect(
                battlefield=[{"name": "Flash Adept", "controller": 0}],
                stack=["Lightning Bolt"],
            ),
            resolve(),
            expect(life=[17, 20], stack=[]),
        ],
        active=1,
    ),
    scenario(
        "keyword-hexproof",
        ["702.11b", "115.1"],
        "A creature with hexproof cannot be the target of a spell or an ability an "
        "opponent controls. Its controller may target it, and a spell that targets "
        "nothing still damages it.",
        [
            seat(["Hexproof Adept", "Forest", "Prodding Rod"], ["Giant Growth"]),
            seat(
                ["Forest", "Prodding Rod", "Mountain", "Mountain", "Mountain"],
                ["Giant Growth", "Sweep Lesson"],
            ),
        ],
        [
            expect(
                cannot=[may(1, cast="Giant Growth"), may(1, activate="Prodding Rod")],
                can=[
                    may(0, cast="Giant Growth"),
                    ROD_TAPS,
                    may(1, cast="Sweep Lesson"),
                ],
            ),
            cast(0, "Giant Growth"),
            resolve(),
            expect(
                battlefield=[{"name": "Hexproof Adept", "power": 5, "toughness": 5}]
            ),
            cast(1, "Sweep Lesson"),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Hexproof Adept", "power": 5, "toughness": 5, "damage": 2}
                ]
            ),
        ],
        active=1,
    ),
    scenario(
        "keyword-shroud",
        ["702.18a", "115.1"],
        "A creature with shroud cannot be the target of any spell or ability, its "
        "controller's included. A spell that targets nothing still damages it.",
        [
            seat(["Shroud Adept", "Forest", "Prodding Rod"], ["Giant Growth"]),
            seat(
                ["Forest", "Mountain", "Mountain", "Mountain"],
                ["Giant Growth", "Sweep Lesson"],
            ),
        ],
        [
            expect(
                cannot=[
                    may(1, cast="Giant Growth"),
                    may(0, cast="Giant Growth"),
                    ROD_TAPS,
                ],
                can=[may(1, cast="Sweep Lesson")],
            ),
            cast(1, "Sweep Lesson"),
            resolve(),
            expect(
                absent=["Shroud Adept"],
                zones=[{"card": "Shroud Adept", "zone": "graveyard"}],
            ),
        ],
        active=1,
    ),
    scenario(
        "keyword-cycling",
        ["702.29a", "701.9", "602.2", "701.2a"],
        "Cycling is an activated ability of the card in its owner's hand: pay the cost "
        "and discard the card, and draw a card when the ability resolves. It may be "
        "activated at any time, the card is in the graveyard before the ability "
        "resolves, and an ability that watches for a discard triggers. The card has no "
        "such ability in the graveyard.",
        [
            seat(
                ["Forest", "Forest", "Forest", "Forest", "Discard Adept"],
                ["Cycling Adept"],
                library=["Mountain", "Island"],
            ),
            seat(),
        ],
        [
            expect(
                can=[may(0, activate="Cycling Adept")],
                cannot=[may(0, cast="Cycling Adept")],
            ),
            activate(0, "Cycling Adept"),
            expect(
                stack=["ability of Discard Adept", "ability of Cycling Adept"],
                hand=[0, 0],
                zones=[{"card": "Cycling Adept", "zone": "graveyard"}],
                battlefield=[{"name": "Forest", "count": 2, "tapped": True}],
                cannot=[may(0, activate="Cycling Adept")],
            ),
            resolve(),
            expect(life=[21, 20], stack=["ability of Cycling Adept"], hand=[0, 0]),
            resolve(),
            expect(
                stack=[],
                hand=[1, 0],
                library=[1, 0],
                zones=[{"card": "Mountain", "zone": "hand"}],
            ),
        ],
        active=1,
    ),
    scenario(
        "keyword-kicker",
        ["702.33a", "702.33d", "601.2b", "614.12"],
        "A spell with kicker may be cast with its kicker cost paid as well. A creature "
        "that enters with two +1/+1 counters if it was kicked enters with none when it "
        "was not, and a kicked instant does what it says for a kicked spell.",
        [
            seat(
                [
                    "Forest",
                    "Forest",
                    "Forest",
                    "Forest",
                    "Forest",
                    "Forest",
                    "Mountain",
                    "Mountain",
                    "Mountain",
                ],
                ["Kicker Adept", "Kicker Adept", "Kicker Lesson"],
            ),
            seat(),
        ],
        [
            cast(0, "Kicker Adept", "no"),
            expect(battlefield=[{"name": "Forest", "count": 2, "tapped": True}]),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Kicker Adept",
                        "count": 1,
                        "power": 2,
                        "toughness": 2,
                        "counters": {},
                    }
                ]
            ),
            cast(0, "Kicker Adept", "yes"),
            expect(battlefield=[{"name": "Forest", "count": 6, "tapped": True}]),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Kicker Adept",
                        "count": 1,
                        "power": 2,
                        "toughness": 2,
                        "counters": {},
                    },
                    {
                        "name": "Kicker Adept",
                        "count": 1,
                        "power": 4,
                        "toughness": 4,
                        "counters": {"+1/+1": 2},
                    },
                ]
            ),
            cast(0, "Kicker Lesson", "yes", target("player 1")),
            expect(battlefield=[{"name": "Mountain", "count": 3, "tapped": True}]),
            resolve(),
            expect(life=[20, 16]),
        ],
    ),
    scenario(
        "keyword-flashback",
        ["702.34a", "601.2a"],
        "A card with flashback may be cast from its owner's graveyard for its "
        "flashback cost. Cast from the hand it goes to the graveyard as it resolves; "
        "cast with flashback it is exiled, and cannot be cast again.",
        [
            seat(
                ["Mountain", "Mountain", "Mountain", "Mountain", "Mountain"],
                ["Flashback Lesson"],
            ),
            seat(),
        ],
        [
            cast(0, "Flashback Lesson", target("player 1")),
            resolve(),
            expect(
                life=[20, 18],
                zones=[{"card": "Flashback Lesson", "zone": "graveyard"}],
                can=[may(0, cast="Flashback Lesson")],
            ),
            cast(0, "Flashback Lesson", target("player 1"), alternative="flashback"),
            expect(
                stack=["Flashback Lesson"],
                battlefield=[{"name": "Mountain", "count": 5, "tapped": True}],
            ),
            resolve(),
            expect(
                life=[20, 16],
                zones=[{"card": "Flashback Lesson", "zone": "exile"}],
                stack=[],
            ),
        ],
    ),
    scenario(
        "keyword-landwalk",
        ["702.14c"],
        "A creature with a landwalk ability cannot be blocked while the defending "
        "player controls a land of that kind. The attacking player's own lands do not "
        "matter.",
        [
            seat(["Swampwalk Adept", "Forestwalk Adept", "Swamp"]),
            seat(["Forest", "Grizzly Bears"]),
        ],
        [
            expect(
                can_block=[pair("Grizzly Bears", "Swampwalk Adept")],
                cannot_block=[pair("Grizzly Bears", "Forestwalk Adept")],
            ),
            begin(
                "declare_attackers",
                attack("Swampwalk Adept"),
                attack("Forestwalk Adept"),
            ),
            begin("declare_blockers", block("Grizzly Bears", "Swampwalk Adept")),
            begin("combat_damage"),
            expect(
                life=[20, 18],
                absent=["Swampwalk Adept", "Grizzly Bears"],
                battlefield=[{"name": "Forestwalk Adept", "damage": 0}],
            ),
        ],
    ),
    scenario(
        "keyword-fear",
        ["702.36b"],
        "A creature with fear can be blocked only by artifact creatures and black "
        "creatures.",
        [
            seat(["Fear Adept"]),
            seat(["Grizzly Bears", "Artifact Adept", "Black Adept"]),
        ],
        [
            expect(
                can_block=[
                    pair("Artifact Adept", "Fear Adept"),
                    pair("Black Adept", "Fear Adept"),
                ],
                cannot_block=[pair("Grizzly Bears", "Fear Adept")],
            ),
            begin("declare_attackers", attack("Fear Adept")),
            begin("declare_blockers", block("Artifact Adept", "Fear Adept")),
            begin("combat_damage"),
            expect(
                life=[20, 20],
                absent=["Artifact Adept"],
                battlefield=[{"name": "Fear Adept", "damage": 1}],
            ),
        ],
    ),
    scenario(
        "keyword-intimidate",
        ["702.13b"],
        "A creature with intimidate can be blocked only by artifact creatures and "
        "creatures that share a colour with it.",
        [
            seat(["Intimidate Adept"]),
            seat(["Grizzly Bears", "Raging Goblin", "Artifact Adept"]),
        ],
        [
            expect(
                can_block=[
                    pair("Artifact Adept", "Intimidate Adept"),
                    pair("Raging Goblin", "Intimidate Adept"),
                ],
                cannot_block=[pair("Grizzly Bears", "Intimidate Adept")],
            ),
            begin("declare_attackers", attack("Intimidate Adept")),
            begin("declare_blockers", block("Raging Goblin", "Intimidate Adept")),
            begin("combat_damage"),
            expect(
                life=[20, 20],
                absent=["Raging Goblin"],
                battlefield=[{"name": "Intimidate Adept", "damage": 1}],
            ),
        ],
    ),
    scenario(
        "keyword-shadow",
        ["702.28b"],
        "A creature with shadow can be blocked only by creatures with shadow, and can "
        "block only creatures with shadow.",
        [
            seat(["Shadow Adept", "Raging Goblin"]),
            seat(["Shadow Adept", "Grizzly Bears"]),
        ],
        [
            expect(
                can_block=[
                    pair("Shadow Adept (player 1)", "Shadow Adept (player 0)"),
                    pair("Grizzly Bears", "Raging Goblin"),
                ],
                cannot_block=[
                    pair("Grizzly Bears", "Shadow Adept (player 0)"),
                    pair("Shadow Adept (player 1)", "Raging Goblin"),
                ],
            ),
            begin(
                "declare_attackers",
                attack("Shadow Adept (player 0)"),
                attack("Raging Goblin"),
            ),
            begin(
                "declare_blockers",
                block("Shadow Adept (player 1)", "Shadow Adept (player 0)"),
            ),
            begin("combat_damage"),
            expect(life=[20, 19], absent=["Shadow Adept"]),
        ],
    ),
    scenario(
        "keyword-horsemanship",
        ["702.31b"],
        "A creature with horsemanship can be blocked only by creatures with "
        "horsemanship. Unlike shadow, it may itself block a creature without it.",
        [
            seat(["Horsemanship Adept", "Raging Goblin"]),
            seat(["Horsemanship Adept", "Grizzly Bears"]),
        ],
        [
            expect(
                can_block=[
                    pair(
                        "Horsemanship Adept (player 1)", "Horsemanship Adept (player 0)"
                    ),
                    pair("Horsemanship Adept (player 1)", "Raging Goblin"),
                ],
                cannot_block=[pair("Grizzly Bears", "Horsemanship Adept (player 0)")],
            ),
            begin("declare_attackers", attack("Raging Goblin")),
            begin(
                "declare_blockers",
                block("Horsemanship Adept (player 1)", "Raging Goblin"),
            ),
            begin("combat_damage"),
            expect(
                life=[20, 20],
                absent=["Raging Goblin"],
                battlefield=[
                    {"name": "Horsemanship Adept", "controller": 1, "damage": 1}
                ],
            ),
        ],
    ),
    scenario(
        "keyword-skulk",
        ["702.118b"],
        "A creature with skulk cannot be blocked by a creature with greater power. The "
        "powers are compared as they are when blockers are declared, so a creature "
        "made larger can no longer block it.",
        [
            seat(["Skulk Adept"]),
            seat(["Grizzly Bears", "Stout Adept", "Forest"], ["Giant Growth"]),
        ],
        [
            expect(
                can_block=[pair("Grizzly Bears", "Skulk Adept")],
                cannot_block=[pair("Stout Adept", "Skulk Adept")],
            ),
            begin("declare_attackers", attack("Skulk Adept")),
            cast(1, "Giant Growth", target("Grizzly Bears")),
            resolve(),
            expect(
                cannot_block=[
                    pair("Grizzly Bears", "Skulk Adept"),
                    pair("Stout Adept", "Skulk Adept"),
                ]
            ),
            begin("declare_blockers"),
            begin("combat_damage"),
            expect(life=[20, 18]),
        ],
    ),
    scenario(
        "keyword-prowess",
        ["702.108a", "603.3b", "514.2"],
        "Prowess triggers when its controller casts a spell that is not a creature "
        "spell, and not when that player casts a creature spell or an opponent casts "
        "anything. The ability goes on the stack above the spell and resolves first, "
        "and the +1/+1 lasts until the end of the turn.",
        [
            seat(
                ["Prowess Adept", "Forest", "Forest", "Mountain"],
                ["Lightning Bolt", "Grizzly Bears"],
            ),
            seat(["Mountain"], ["Lightning Bolt"]),
        ],
        [
            cast(0, "Grizzly Bears"),
            expect(stack=["Grizzly Bears"]),
            resolve(),
            cast(1, "Lightning Bolt", target("player 0")),
            expect(stack=["Lightning Bolt"]),
            resolve(),
            cast(0, "Lightning Bolt", target("player 1")),
            expect(stack=["ability of Prowess Adept", "Lightning Bolt"]),
            resolve(),
            expect(
                stack=["Lightning Bolt"],
                battlefield=[{"name": "Prowess Adept", "power": 2, "toughness": 3}],
            ),
            resolve(),
            expect(life=[17, 17]),
            {"end_turn": {}},
            expect(battlefield=[{"name": "Prowess Adept", "power": 1, "toughness": 2}]),
        ],
    ),
    scenario(
        "keyword-persist",
        ["702.79a", "704.5q", "603.10a", "400.7"],
        "A creature with persist that dies with no -1/-1 counter on it returns with "
        "one. A +1/+1 counter put on it then removes the -1/-1 counter and itself, so "
        "it returns again the next time it dies; with the -1/-1 counter still on it, "
        "it does not.",
        [
            seat(["Persist Adept", "Forest"], ["Growth Lesson"]),
            seat(
                ["Mountain", "Mountain", "Mountain"],
                ["Lightning Bolt", "Lightning Bolt", "Lightning Bolt"],
            ),
        ],
        [
            cast(1, "Lightning Bolt", target("Persist Adept")),
            resolve(),
            expect(
                stack=["ability of Persist Adept"],
                zones=[{"card": "Persist Adept", "zone": "graveyard"}],
            ),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Persist Adept",
                        "power": 1,
                        "toughness": 1,
                        "counters": {"-1/-1": 1},
                    }
                ]
            ),
            cast(0, "Growth Lesson"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Persist Adept",
                        "power": 2,
                        "toughness": 2,
                        "counters": {},
                    }
                ]
            ),
            cast(1, "Lightning Bolt", target("Persist Adept")),
            resolve(),
            expect(stack=["ability of Persist Adept"]),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Persist Adept",
                        "power": 1,
                        "toughness": 1,
                        "counters": {"-1/-1": 1},
                    }
                ]
            ),
            cast(1, "Lightning Bolt", target("Persist Adept")),
            resolve(),
            expect(
                stack=[],
                absent=["Persist Adept"],
                zones=[{"card": "Persist Adept", "zone": "graveyard"}],
            ),
        ],
    ),
    scenario(
        "keyword-undying",
        ["702.93a"],
        "A creature with undying that dies with no +1/+1 counter on it returns with "
        "one, and does not return when it dies with that counter on it.",
        [
            seat(["Undying Adept"]),
            seat(["Mountain", "Mountain"], ["Lightning Bolt", "Lightning Bolt"]),
        ],
        [
            cast(1, "Lightning Bolt", target("Undying Adept")),
            resolve(times=2),
            expect(
                battlefield=[
                    {
                        "name": "Undying Adept",
                        "power": 2,
                        "toughness": 2,
                        "counters": {"+1/+1": 1},
                    }
                ]
            ),
            cast(1, "Lightning Bolt", target("Undying Adept")),
            resolve(),
            expect(
                stack=[],
                absent=["Undying Adept"],
                zones=[{"card": "Undying Adept", "zone": "graveyard"}],
            ),
        ],
        active=1,
    ),
    scenario(
        "keyword-exalted",
        ["702.83a", "702.83b", "514.2"],
        "Each instance of exalted triggers when a creature its controller controls "
        "attacks alone, and gives that creature +1/+1 until the end of the turn. Two "
        "instances make a 2/2 that attacks alone a 4/4.",
        [
            seat(["Exalted Adept", "Exalted Adept", "Grizzly Bears", "Raging Goblin"]),
            seat(),
        ],
        [
            begin("declare_attackers", attack("Grizzly Bears")),
            expect(stack=["ability of Exalted Adept", "ability of Exalted Adept"]),
            resolve(times=2),
            expect(
                battlefield=[
                    {
                        "name": "Grizzly Bears",
                        "power": 4,
                        "toughness": 4,
                        "attacking": True,
                    },
                    {"name": "Exalted Adept", "count": 2, "power": 1, "toughness": 1},
                ]
            ),
            begin("combat_damage"),
            expect(life=[20, 16]),
            {"end_turn": {}},
            expect(battlefield=[{"name": "Grizzly Bears", "power": 2, "toughness": 2}]),
        ],
    ),
    scenario(
        "keyword-exalted-not-alone",
        ["702.83b"],
        "A creature attacks alone only if it is the one creature declared as an "
        "attacker. When two attack, exalted does not trigger.",
        [seat(["Exalted Adept", "Grizzly Bears", "Raging Goblin"]), seat()],
        [
            begin(
                "declare_attackers", attack("Grizzly Bears"), attack("Raging Goblin")
            ),
            expect(stack=[]),
            begin("combat_damage"),
            expect(life=[20, 17]),
        ],
    ),
    scenario(
        "keyword-annihilator",
        ["702.86a", "701.21a", "508.1"],
        "When a creature with annihilator 2 attacks, the defending player sacrifices "
        "two permanents of that player's choice. The ability resolves before blockers "
        "are declared, so a creature sacrificed to it does not block.",
        [
            seat(["Annihilator Adept"]),
            seat(["Forest", "Grizzly Bears", "Raging Goblin"]),
        ],
        [
            begin("declare_attackers", attack("Annihilator Adept")),
            expect(stack=["ability of Annihilator Adept"]),
            resolve(chosen("Forest"), chosen("Grizzly Bears")),
            expect(
                absent=["Forest", "Grizzly Bears"],
                zones=[
                    {"card": "Forest", "zone": "graveyard"},
                    {"card": "Grizzly Bears", "zone": "graveyard"},
                ],
            ),
            begin("declare_blockers", block("Raging Goblin", "Annihilator Adept")),
            begin("combat_damage"),
            expect(
                life=[20, 20],
                absent=["Raging Goblin"],
                battlefield=[{"name": "Annihilator Adept", "damage": 1}],
            ),
        ],
    ),
    scenario(
        "keyword-afterlife",
        ["702.135a", "111.1"],
        "When a creature with afterlife 2 dies, its controller creates two 1/1 white "
        "and black Spirit creature tokens with flying.",
        [seat(["Afterlife Adept"]), seat(["Mountain"], ["Lightning Bolt"])],
        [
            cast(1, "Lightning Bolt", target("Afterlife Adept")),
            resolve(),
            expect(stack=["ability of Afterlife Adept"], absent=["Spirit"]),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Spirit",
                        "count": 2,
                        "controller": 0,
                        "power": 1,
                        "toughness": 1,
                        "colours": ["white", "black"],
                        "types": ["creature"],
                        "subtypes": ["spirit"],
                        "keywords": ["flying"],
                        "token": True,
                    }
                ]
            ),
        ],
        active=1,
    ),
    scenario(
        "keyword-bushido",
        ["702.45a", "509.1", "510.1"],
        "A creature with bushido 2 that becomes blocked gets +2/+2 until the end of "
        "the turn. It becomes blocked once however many creatures block it, so two "
        "blockers make one trigger: the 2/2 is a 4/4, kills a 2/2 and a 1/1, and "
        "survives their 3 damage.",
        [seat(["Bushido Adept"]), seat(["Grizzly Bears", "Raging Goblin"])],
        [
            begin("declare_attackers", attack("Bushido Adept")),
            begin(
                "declare_blockers",
                block("Grizzly Bears", "Bushido Adept"),
                block("Raging Goblin", "Bushido Adept"),
            ),
            expect(stack=["ability of Bushido Adept"]),
            resolve(),
            expect(battlefield=[{"name": "Bushido Adept", "power": 4, "toughness": 4}]),
            begin("combat_damage"),
            expect(
                absent=["Grizzly Bears", "Raging Goblin"],
                life=[20, 20],
                battlefield=[{"name": "Bushido Adept", "damage": 3}],
            ),
        ],
    ),
    scenario(
        "keyword-bushido-blocks",
        ["702.45a"],
        "Bushido also triggers when the creature blocks.",
        [seat(["Stout Adept"]), seat(["Bushido Adept"])],
        [
            begin("declare_attackers", attack("Stout Adept")),
            begin("declare_blockers", block("Bushido Adept", "Stout Adept")),
            expect(stack=["ability of Bushido Adept"]),
            resolve(),
            begin("combat_damage"),
            expect(
                absent=["Stout Adept"],
                battlefield=[{"name": "Bushido Adept", "power": 4, "damage": 3}],
            ),
        ],
    ),
    scenario(
        "keyword-battle-cry",
        ["702.91a"],
        "When a creature with battle cry attacks, each other attacking creature gets "
        "+1/+0 until the end of the turn. The creature itself and a creature that "
        "stays back get nothing.",
        [seat(["Battle Cry Adept", "Grizzly Bears", "Raging Goblin"]), seat()],
        [
            begin(
                "declare_attackers", attack("Battle Cry Adept"), attack("Grizzly Bears")
            ),
            expect(stack=["ability of Battle Cry Adept"]),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Battle Cry Adept", "power": 2, "toughness": 2},
                    {"name": "Grizzly Bears", "power": 3, "toughness": 2},
                    {"name": "Raging Goblin", "power": 1, "toughness": 1},
                ]
            ),
            begin("combat_damage"),
            expect(life=[20, 15]),
        ],
    ),
    scenario(
        "keyword-afflict",
        ["702.130a", "506.4", "508.5"],
        "When a creature with afflict 3 becomes blocked, the defending player loses 3 "
        "life. A creature that attacks a planeswalker has that planeswalker's "
        "controller as its defending player.",
        [seat(["Afflict Adept"]), seat(["Grizzly Bears", "Adept Walker"])],
        [
            begin("declare_attackers", attack("Afflict Adept", "Adept Walker")),
            expect(stack=[]),
            begin("declare_blockers", block("Grizzly Bears", "Afflict Adept")),
            expect(stack=["ability of Afflict Adept"]),
            resolve(),
            expect(life=[20, 17]),
            begin("combat_damage"),
            expect(
                life=[20, 17],
                absent=["Afflict Adept", "Grizzly Bears"],
                battlefield=[{"name": "Adept Walker", "counters": {"loyalty": 3}}],
            ),
        ],
    ),
    scenario(
        "keyword-afflict-attacking-a-battle",
        ["702.130a", "310", "508.5"],
        "A creature that attacks a battle has the battle's protector as its defending "
        "player, not the battle's controller. So when it is blocked, afflict makes the "
        "protector lose the life, and the attacking player, who controls the battle, "
        "loses none.",
        [seat(["Afflict Adept", "Plain Battle"]), seat(["Grizzly Bears"])],
        [
            begin("declare_attackers", attack("Afflict Adept", "Plain Battle")),
            begin("declare_blockers", block("Grizzly Bears", "Afflict Adept")),
            expect(stack=["ability of Afflict Adept"]),
            resolve(),
            expect(life=[20, 17]),
        ],
    ),
    scenario(
        "keyword-evolve",
        ["702.100a", "603.4"],
        "Evolve triggers when a creature with greater power or greater toughness "
        "enters under the same player's control, and puts a +1/+1 counter on the "
        "creature that has it. An equal creature does not trigger it. The comparison "
        "is made again as the ability resolves: the creature with evolve is made "
        "larger in response, and gets no counter.",
        [
            seat(
                [
                    "Evolve Adept",
                    "Forest",
                    "Forest",
                    "Forest",
                    "Forest",
                    "Forest",
                    "Forest",
                ],
                ["Grizzly Bears", "Grizzly Bears", "Guard Adept"],
            ),
            seat(["Forest"], ["Giant Growth"]),
        ],
        [
            cast(0, "Grizzly Bears"),
            resolve(),
            expect(stack=["ability of Evolve Adept"]),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Evolve Adept",
                        "power": 2,
                        "toughness": 2,
                        "counters": {"+1/+1": 1},
                    }
                ]
            ),
            cast(0, "Grizzly Bears"),
            resolve(),
            expect(stack=[]),
            cast(0, "Guard Adept"),
            resolve(),
            expect(stack=["ability of Evolve Adept"]),
            cast(1, "Giant Growth", target("Evolve Adept")),
            resolve(),
            expect(
                stack=["ability of Evolve Adept"],
                battlefield=[{"name": "Evolve Adept", "power": 5, "toughness": 5}],
            ),
            resolve(),
            expect(
                stack=[],
                battlefield=[
                    {
                        "name": "Evolve Adept",
                        "power": 5,
                        "toughness": 5,
                        "counters": {"+1/+1": 1},
                    }
                ],
            ),
        ],
    ),
    scenario(
        "keyword-infect",
        ["702.90b", "702.90c", "120.3", "514.2"],
        "Damage from a source with infect gives a player that many poison counters and "
        "takes no life, and puts that many -1/-1 counters on a creature and marks no "
        "damage. The counters stay when the turn ends.",
        [seat(["Infect Adept", "Infect Adept"]), seat(["Stout Adept"])],
        [
            begin("declare_attackers", attack("Infect Adept"), attack("Infect Adept")),
            begin("declare_blockers", block("Stout Adept", "Infect Adept")),
            begin("combat_damage"),
            expect(
                life=[20, 20],
                counters=[{}, {"poison": 2}],
                battlefield=[
                    {
                        "name": "Stout Adept",
                        "power": 1,
                        "toughness": 1,
                        "damage": 0,
                        "counters": {"-1/-1": 2},
                    },
                    {"name": "Infect Adept", "count": 1},
                ],
            ),
            {"end_combat": {}},
            {"end_turn": {}},
            expect(
                battlefield=[
                    {
                        "name": "Stout Adept",
                        "power": 1,
                        "toughness": 1,
                        "counters": {"-1/-1": 2},
                    }
                ]
            ),
        ],
    ),
    scenario(
        "keyword-infect-tenth-counter",
        ["702.90b", "704.5c", "104.3d"],
        "A player with ten poison counters loses the game.",
        [seat(["Infect Adept"]), seat(counters={"poison": 8})],
        [
            begin("declare_attackers", attack("Infect Adept")),
            begin("combat_damage"),
            expect(life=[20, 20], counters=[{}, {"poison": 10}], lost=[False, True]),
        ],
    ),
    scenario(
        "keyword-wither",
        ["702.80a", "120.3", "704.5f", "702.79a"],
        "Damage from a source with wither puts that many -1/-1 counters on a creature. "
        "A 2/2 with persist dealt 2 such damage dies for having no toughness, with the "
        "counters on it, so persist does not return it. Damage from the same source "
        "takes life from a player as usual.",
        [seat(["Wither Adept", "Wither Adept"]), seat(["Persist Adept"])],
        [
            begin("declare_attackers", attack("Wither Adept"), attack("Wither Adept")),
            begin("declare_blockers", block("Persist Adept", "Wither Adept")),
            begin("combat_damage"),
            expect(
                life=[20, 18],
                counters=[{}, {}],
                stack=[],
                absent=["Persist Adept"],
                zones=[{"card": "Persist Adept", "zone": "graveyard"}],
                battlefield=[{"name": "Wither Adept", "count": 1}],
            ),
        ],
    ),
    scenario(
        "keyword-toxic",
        ["702.164", "120.3"],
        "Combat damage a creature with toxic 2 deals to a player takes life as usual "
        "and also gives that player two poison counters. Combat damage it deals to a "
        "creature is only damage.",
        [seat(["Toxic Adept", "Toxic Adept"]), seat(["Grizzly Bears"])],
        [
            begin("declare_attackers", attack("Toxic Adept"), attack("Toxic Adept")),
            begin("declare_blockers", block("Grizzly Bears", "Toxic Adept")),
            begin("combat_damage"),
            expect(
                life=[20, 19],
                counters=[{}, {"poison": 2}],
                battlefield=[
                    {"name": "Grizzly Bears", "damage": 1, "counters": {}},
                    {"name": "Toxic Adept", "count": 1},
                ],
            ),
        ],
    ),
    scenario(
        "keyword-poisonous",
        ["702.70a"],
        "Poisonous is a triggered ability: when the creature deals combat damage to a "
        "player, that player gets three poison counters as the ability resolves, "
        "whatever the damage was.",
        [seat(["Poisonous Adept"]), seat()],
        [
            begin("declare_attackers", attack("Poisonous Adept")),
            begin("combat_damage"),
            expect(
                life=[20, 19], counters=[{}, {}], stack=["ability of Poisonous Adept"]
            ),
            resolve(),
            expect(life=[20, 19], counters=[{}, {"poison": 3}], stack=[]),
        ],
    ),
    scenario(
        "keyword-counter",
        ["701.6a"],
        "A countered spell is removed from the stack and put into its owner's "
        "graveyard, and does nothing. A spell that cannot be countered may still be "
        "targeted by a spell that counters, which then does nothing to it, and it "
        "resolves.",
        [
            seat(
                ["Forest", "Forest", "Forest", "Forest"],
                ["Grizzly Bears", "Steadfast Adept"],
            ),
            seat(
                ["Island", "Island", "Island", "Island"],
                ["Counter Lesson", "Counter Lesson"],
            ),
        ],
        [
            cast(0, "Grizzly Bears"),
            cast(1, "Counter Lesson"),
            expect(stack=["Counter Lesson", "Grizzly Bears"]),
            resolve(),
            expect(
                stack=[],
                graveyard=[1, 1],
                zones=[{"card": "Grizzly Bears", "zone": "graveyard"}],
                absent=["Grizzly Bears"],
            ),
            cast(0, "Steadfast Adept"),
            cast(1, "Counter Lesson"),
            resolve(),
            expect(stack=["Steadfast Adept"], graveyard=[1, 2]),
            resolve(),
            expect(
                stack=[], battlefield=[{"name": "Steadfast Adept", "controller": 0}]
            ),
        ],
    ),
    scenario(
        "keyword-create",
        ["701.7a", "111.1", "704.5d"],
        "A spell that creates tokens puts them onto the battlefield under its "
        "controller's control. A token that dies is put into the graveyard and then "
        "ceases to exist, so no card is left there.",
        [
            seat(["Plains", "Plains"], ["Token Lesson"]),
            seat(["Mountain"], ["Lightning Bolt"]),
        ],
        [
            cast(0, "Token Lesson"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Recruit",
                        "count": 2,
                        "controller": 0,
                        "token": True,
                        "power": 1,
                        "toughness": 1,
                        "subtypes": ["soldier"],
                        "colours": ["white"],
                    }
                ],
                graveyard=[1, 0],
            ),
            cast(1, "Lightning Bolt", target("Recruit")),
            resolve(),
            expect(battlefield=[{"name": "Recruit", "count": 1}], graveyard=[1, 1]),
        ],
    ),
    scenario(
        "keyword-destroy",
        ["701.8a", "603.3a", "702.135a"],
        "A destroyed permanent goes to its owner's graveyard, even while another "
        "player controls it. Its ability that triggers on dying is controlled by the "
        "player who controlled it as it died.",
        [
            seat(
                ["Mountain", "Mountain", "Mountain", "Swamp", "Swamp"],
                ["Threaten", "Destroy Lesson"],
            ),
            seat(["Afterlife Adept"]),
        ],
        [
            cast(0, "Threaten"),
            resolve(),
            expect(battlefield=[{"name": "Afterlife Adept", "controller": 0}]),
            cast(0, "Destroy Lesson"),
            resolve(),
            expect(
                absent=["Afterlife Adept"],
                graveyard=[2, 1],
                stack=["ability of Afterlife Adept"],
            ),
            resolve(),
            expect(battlefield=[{"name": "Spirit", "count": 2, "controller": 0}]),
        ],
    ),
    scenario(
        "keyword-discard",
        ["701.9a", "701.9b"],
        "A player told to discard two cards chooses which, and puts them from hand "
        "into the graveyard. An ability that watches for that player's discards "
        "triggers once for each card.",
        [
            seat(["Swamp", "Swamp"], ["Discard Lesson"]),
            seat(["Discard Adept"], ["Grizzly Bears", "Lightning Bolt", "Island"]),
        ],
        [
            cast(0, "Discard Lesson", target("player 1")),
            resolve(chosen("Lightning Bolt"), chosen("Island")),
            expect(
                hand=[0, 1],
                graveyard=[1, 2],
                zones=[{"card": "Grizzly Bears", "zone": "hand"}],
                stack=["ability of Discard Adept", "ability of Discard Adept"],
            ),
            resolve(times=2),
            expect(life=[20, 22]),
        ],
    ),
    scenario(
        "keyword-double",
        ["701.10"],
        "To double a creature's power is to give it +X/+0, where X is its power as the "
        "effect begins. A 2/2 given +3/+3 and then doubled is a 10/5 until the end of "
        "the turn.",
        [
            seat(
                ["Grizzly Bears", "Forest", "Mountain"],
                ["Giant Growth", "Double Lesson"],
            ),
            seat(),
        ],
        [
            cast(0, "Giant Growth"),
            resolve(),
            cast(0, "Double Lesson"),
            resolve(),
            expect(
                battlefield=[{"name": "Grizzly Bears", "power": 10, "toughness": 5}]
            ),
            {"end_turn": {}},
            expect(battlefield=[{"name": "Grizzly Bears", "power": 2, "toughness": 2}]),
        ],
    ),
    scenario(
        "keyword-exile",
        ["701.13a", "702.79a"],
        "An exiled creature goes to exile and does not die, so its persist ability "
        "does not trigger.",
        [seat(["Plains"], ["Exile Lesson"]), seat(["Persist Adept"])],
        [
            cast(0, "Exile Lesson"),
            resolve(),
            expect(
                stack=[],
                absent=["Persist Adept"],
                zones=[{"card": "Persist Adept", "zone": "exile"}],
                graveyard=[1, 0],
            ),
        ],
    ),
    scenario(
        "keyword-fight",
        ["701.14a", "701.14b"],
        "Two creatures that fight each deal damage equal to their power to the other. "
        "A creature told to fight that has left the battlefield deals no damage, and "
        "neither does the other creature.",
        [
            seat(
                ["Stout Adept", "Forest", "Forest", "Forest", "Forest"],
                ["Fight Lesson", "Fierce Adept"],
            ),
            seat(["Grizzly Bears", "Guard Adept", "Mountain"], ["Lightning Bolt"]),
        ],
        [
            cast(0, "Fight Lesson", target("Grizzly Bears")),
            resolve(),
            expect(
                absent=["Grizzly Bears"],
                battlefield=[{"name": "Stout Adept", "damage": 2}],
            ),
            cast(0, "Fierce Adept"),
            resolve(target("Guard Adept")),
            expect(stack=["ability of Fierce Adept"]),
            cast(1, "Lightning Bolt", target("Fierce Adept")),
            resolve(),
            expect(absent=["Fierce Adept"], stack=["ability of Fierce Adept"]),
            resolve(),
            expect(stack=[], battlefield=[{"name": "Guard Adept", "damage": 0}]),
        ],
    ),
    scenario(
        "keyword-investigate",
        ["701.16a", "111"],
        'To investigate is to create a Clue: a colourless artifact token with "{2}, '
        'sacrifice this: draw a card". Sacrificing it is part of the cost, so it is '
        "gone before the ability resolves.",
        [
            seat(
                ["Island", "Forest", "Forest"],
                ["Clue Lesson"],
                library=["Grizzly Bears"],
            ),
            seat(),
        ],
        [
            cast(0, "Clue Lesson"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Clue",
                        "token": True,
                        "types": ["artifact"],
                        "subtypes": ["clue"],
                    }
                ]
            ),
            activate(0, "Clue"),
            expect(absent=["Clue"], stack=["ability of Clue"], hand=[0, 0]),
            resolve(),
            expect(hand=[1, 0], library=[0, 0], graveyard=[1, 0]),
        ],
    ),
    scenario(
        "keyword-mill",
        ["701.17a", "704.5b"],
        "A player who mills three cards puts the top three of their library into their "
        "graveyard. With fewer cards left, all of them are milled, and the player does "
        "not lose for it: only drawing from an empty library loses.",
        [
            seat(["Island", "Island"], ["Mill Lesson", "Mill Lesson"]),
            seat(library=["Plains", "Plains", "Plains", "Plains", "Plains"]),
        ],
        [
            cast(0, "Mill Lesson", target("player 1")),
            resolve(),
            expect(library=[0, 2], graveyard=[1, 3]),
            cast(0, "Mill Lesson", target("player 1")),
            resolve(),
            expect(library=[0, 0], graveyard=[2, 5], lost=[False, False]),
        ],
    ),
    scenario(
        "keyword-sacrifice",
        ["701.21a", "702.12b"],
        "A player told to sacrifice a creature chooses one of their own and puts it "
        "into the graveyard. Sacrificing is not destroying, so an indestructible "
        "creature is sacrificed all the same.",
        [
            seat(["Swamp", "Grizzly Bears"], ["Edict Lesson"]),
            seat(["Unbreakable Adept", "Forest"]),
        ],
        [
            cast(0, "Edict Lesson", target("player 1")),
            resolve(),
            expect(
                absent=["Unbreakable Adept"],
                battlefield=[{"name": "Grizzly Bears", "controller": 0}],
                zones=[{"card": "Unbreakable Adept", "zone": "graveyard"}],
            ),
        ],
    ),
    scenario(
        "keyword-scry",
        ["701.22a"],
        "To scry 2 is to look at the top two cards of the library and put any of them "
        "on the bottom. The card put on the bottom is drawn last; the card kept on top "
        "is drawn next.",
        [
            seat(
                ["Island"],
                ["Scry Lesson"],
                library=["Grizzly Bears", "Raging Goblin", "Llanowar Elves"],
            ),
            seat(),
        ],
        [
            cast(0, "Scry Lesson"),
            resolve("yes", "no"),
            expect(
                hand=[1, 0],
                library=[2, 0],
                zones=[{"card": "Raging Goblin", "zone": "hand"}],
            ),
            begin("draw"),
            expect(
                hand=[2, 0],
                zones=[
                    {"card": "Llanowar Elves", "zone": "hand"},
                    {"card": "Grizzly Bears", "zone": "library"},
                ],
            ),
        ],
    ),
    scenario(
        "keyword-surveil",
        ["701.25a"],
        "To surveil 2 is to look at the top two cards of the library and put any of "
        "them into the graveyard. The card kept on top is the one drawn next.",
        [
            seat(
                ["Island"],
                ["Surveil Lesson"],
                library=["Grizzly Bears", "Raging Goblin", "Llanowar Elves"],
            ),
            seat(),
        ],
        [
            cast(0, "Surveil Lesson"),
            resolve("yes", "no"),
            expect(
                hand=[1, 0],
                library=[1, 0],
                graveyard=[2, 0],
                zones=[
                    {"card": "Raging Goblin", "zone": "hand"},
                    {"card": "Grizzly Bears", "zone": "graveyard"},
                ],
            ),
        ],
    ),
    scenario(
        "keyword-search",
        ["701.23"],
        "A player searching a library for a basic land card may put the one found onto "
        "the battlefield as the effect says. A player searching for a card of a stated "
        "quality need not find one, even when the library holds one.",
        [
            seat(
                ["Swamp", "Swamp"],
                ["Search Lesson", "Search Lesson"],
                library=["Grizzly Bears", "Forest", "Island"],
            ),
            seat(),
        ],
        [
            cast(0, "Search Lesson"),
            resolve(chosen("Forest")),
            expect(
                library=[2, 0],
                battlefield=[{"name": "Forest", "tapped": True, "controller": 0}],
                zones=[{"card": "Island", "zone": "library"}],
            ),
            cast(0, "Search Lesson"),
            resolve("no"),
            expect(library=[2, 0], absent=["Island"], hand=[0, 0]),
        ],
    ),
    scenario(
        "keyword-tap-untap",
        ["701.26a", "701.26b", "508.1a"],
        "A tapped creature cannot be declared as an attacker, and untapping it lets it "
        "attack again. Only an untapped permanent can become tapped, so an effect that "
        "taps one already tapped does not trigger what watches for a permanent "
        "becoming tapped.",
        [
            seat(["Grizzly Bears", "Island"], ["Untap Lesson"]),
            seat(["Watchful Adept", "Plains", "Plains"], ["Tap Lesson", "Tap Lesson"]),
        ],
        [
            cast(1, "Tap Lesson", target("Grizzly Bears")),
            resolve(),
            expect(
                stack=["ability of Watchful Adept"],
                battlefield=[{"name": "Grizzly Bears", "tapped": True}],
                cannot_attack=["Grizzly Bears"],
            ),
            resolve(),
            expect(life=[20, 21]),
            cast(1, "Tap Lesson", target("Grizzly Bears")),
            resolve(),
            expect(stack=[], life=[20, 21]),
            cast(0, "Untap Lesson", target("Grizzly Bears")),
            resolve(),
            expect(
                battlefield=[{"name": "Grizzly Bears", "tapped": False}],
                can_attack=["Grizzly Bears"],
            ),
        ],
    ),
    scenario(
        "keyword-populate",
        ["701.36a", "707"],
        "To populate is to create a token that is a copy of a creature token its "
        "controller controls. A creature card on the battlefield is not a token and "
        "cannot be chosen.",
        [
            seat(
                ["Grizzly Bears", "Plains", "Plains", "Forest"],
                ["Raise the Alarm", "Populate Lesson"],
            ),
            seat(),
        ],
        [
            cast(0, "Raise the Alarm"),
            resolve(),
            cast(0, "Populate Lesson"),
            resolve(chosen("Soldier")),
            expect(
                battlefield=[
                    {
                        "name": "Soldier",
                        "count": 3,
                        "token": True,
                        "power": 1,
                        "toughness": 1,
                        "colours": ["white"],
                    },
                    {"name": "Grizzly Bears", "count": 1},
                ]
            ),
        ],
    ),
    scenario(
        "keyword-adapt",
        ["701.46a"],
        "To adapt 2 is to put two +1/+1 counters on the creature if it has none. "
        "Adapting a second time, with the counters still on it, does nothing.",
        [seat(["Adapt Adept", "Forest", "Forest", "Forest", "Forest"]), seat()],
        [
            activate(0, "Adapt Adept"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Adapt Adept",
                        "power": 4,
                        "toughness": 4,
                        "counters": {"+1/+1": 2},
                    }
                ]
            ),
            activate(0, "Adapt Adept"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Adapt Adept",
                        "power": 4,
                        "toughness": 4,
                        "counters": {"+1/+1": 2},
                    }
                ]
            ),
        ],
    ),
    scenario(
        "keyword-amass",
        ["701.47a", "704.5f"],
        "To amass Orcs 2 is to create a 0/0 black Orc Army creature token if its "
        "controller controls no Army, then put two +1/+1 counters on an Army they "
        "control. The token gets its counters before state-based actions are checked, "
        "so it survives; amassing again adds to the same Army.",
        [seat(["Swamp", "Swamp"], ["Amass Lesson", "Amass Lesson"]), seat()],
        [
            cast(0, "Amass Lesson"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Orc Army",
                        "count": 1,
                        "power": 2,
                        "toughness": 2,
                        "token": True,
                        "subtypes": ["orc", "army"],
                        "counters": {"+1/+1": 2},
                    }
                ]
            ),
            cast(0, "Amass Lesson"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Orc Army",
                        "count": 1,
                        "power": 4,
                        "toughness": 4,
                        "counters": {"+1/+1": 4},
                    }
                ]
            ),
        ],
    ),
    scenario(
        "keyword-proliferate",
        ["701.34a"],
        "To proliferate is to choose any number of permanents and players that have "
        "counters and give each one more counter of each kind it already has. A "
        "permanent with two kinds gets one of each, a player gets another poison "
        "counter, and what is not chosen gets nothing.",
        [
            seat(
                [
                    "Island",
                    "Island",
                    {"card": "Grizzly Bears", "counters": {"+1/+1": 1, "charge": 2}},
                ],
                ["Proliferate Lesson"],
            ),
            seat(["Adept Walker"], counters={"poison": 2}),
        ],
        [
            cast(0, "Proliferate Lesson"),
            resolve(target("Grizzly Bears"), target("player 1"), "no"),
            expect(
                counters=[{}, {"poison": 3}],
                battlefield=[
                    {
                        "name": "Grizzly Bears",
                        "power": 4,
                        "toughness": 4,
                        "counters": {"+1/+1": 2, "charge": 3},
                    },
                    {"name": "Adept Walker", "counters": {"loyalty": 3}},
                ],
            ),
        ],
    ),
    scenario(
        "keyword-bolster",
        ["701.39a"],
        "To bolster 2 is to put two +1/+1 counters on the creature with the least "
        "toughness among those its controller controls. When two share the least "
        "toughness the controller chooses one; an opponent's smaller creature is never "
        "chosen. Bolster does not target.",
        [
            seat(
                ["Plains", "Plains", "Grizzly Bears", "Raging Goblin", "Black Adept"],
                ["Bolster Lesson", "Bolster Lesson"],
            ),
            seat(["Hexproof Adept", "Shadow Adept"]),
        ],
        [
            cast(0, "Bolster Lesson"),
            resolve(chosen("Black Adept")),
            expect(
                battlefield=[
                    {"name": "Black Adept", "power": 3, "toughness": 3},
                    {"name": "Raging Goblin", "power": 1, "toughness": 1},
                ]
            ),
            cast(0, "Bolster Lesson"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Raging Goblin",
                        "power": 3,
                        "toughness": 3,
                        "counters": {"+1/+1": 2},
                    },
                    {"name": "Grizzly Bears", "power": 2, "toughness": 2},
                    {"name": "Shadow Adept", "power": 1, "toughness": 1},
                ]
            ),
        ],
    ),
    scenario(
        "keyword-explore",
        ["701.44a"],
        "A creature that explores reveals the top card of its controller's library. A "
        "land is put into the hand and the creature gets nothing; any other card earns "
        "the creature a +1/+1 counter, and its controller may put that card into the "
        "graveyard.",
        [
            seat(
                ["Forest", "Forest", "Forest", "Forest"],
                ["Explore Adept", "Explore Adept"],
                library=["Island", "Grizzly Bears", "Raging Goblin"],
            ),
            seat(),
        ],
        [
            cast(0, "Explore Adept"),
            resolve(),
            expect(stack=["ability of Explore Adept"]),
            resolve(),
            expect(
                hand=[2, 0],
                library=[2, 0],
                zones=[{"card": "Island", "zone": "hand"}],
                battlefield=[
                    {
                        "name": "Explore Adept",
                        "power": 2,
                        "toughness": 2,
                        "counters": {},
                    }
                ],
            ),
            cast(0, "Explore Adept"),
            resolve(),
            resolve("yes"),
            expect(
                hand=[1, 0],
                library=[1, 0],
                graveyard=[1, 0],
                zones=[{"card": "Grizzly Bears", "zone": "graveyard"}],
                battlefield=[
                    {
                        "name": "Explore Adept",
                        "count": 1,
                        "power": 3,
                        "toughness": 3,
                        "counters": {"+1/+1": 1},
                    },
                    {"name": "Explore Adept", "count": 1, "power": 2, "toughness": 2},
                ],
            ),
        ],
    ),
    scenario(
        "keyword-split-second",
        ["702.61a", "605"],
        "While a spell with split second is on the stack, no player may cast a spell "
        "or activate an ability that is not a mana ability. Mana abilities may still "
        "be activated, and once the spell has resolved, players may cast spells again.",
        [
            seat(["Mountain", "Mountain"], ["Split Lesson"]),
            seat(
                ["Grizzly Bears", "Llanowar Elves", "Forest", "Prodding Rod"],
                ["Giant Growth"],
            ),
        ],
        [
            cast(0, "Split Lesson", target("Grizzly Bears")),
            expect(
                cannot=[may(1, cast="Giant Growth"), may(1, activate="Prodding Rod")],
                can=[may(1, activate="Llanowar Elves")],
            ),
            resolve(),
            expect(absent=["Grizzly Bears"], can=[may(1, cast="Giant Growth")]),
        ],
    ),
    scenario(
        "keyword-buyback",
        ["702.27a", "701.6a"],
        "A spell cast with its buyback cost paid is put into its owner's hand as it "
        "resolves, not into the graveyard. Countered, it does not resolve, and goes to "
        "the graveyard all the same.",
        [
            seat(["Mountain"] * 8, ["Buyback Lesson"]),
            seat(["Island", "Island"], ["Counter Lesson"]),
        ],
        [
            cast(0, "Buyback Lesson", "yes", target("player 1")),
            expect(battlefield=[{"name": "Mountain", "count": 4, "tapped": True}]),
            resolve(),
            expect(
                life=[20, 19],
                hand=[1, 1],
                graveyard=[0, 0],
                zones=[{"card": "Buyback Lesson", "zone": "hand"}],
            ),
            cast(0, "Buyback Lesson", "yes", target("player 1")),
            cast(1, "Counter Lesson"),
            resolve(),
            expect(
                life=[20, 19],
                hand=[0, 0],
                stack=[],
                zones=[{"card": "Buyback Lesson", "zone": "graveyard"}],
            ),
        ],
    ),
    scenario(
        "keyword-evoke",
        ["702.74a", "603.3b"],
        "A creature cast for its evoke cost is sacrificed when it enters, but its "
        "other ability that triggers on entering still resolves. Cast for its mana "
        "cost, it stays.",
        [seat(["Plains"] * 5, ["Evoke Adept", "Evoke Adept"]), seat()],
        [
            cast(0, "Evoke Adept", alternative="evoke"),
            expect(battlefield=[{"name": "Plains", "count": 1, "tapped": True}]),
            resolve(),
            expect(stack=["ability of Evoke Adept", "ability of Evoke Adept"]),
            resolve(times=2),
            expect(
                life=[23, 20],
                absent=["Evoke Adept"],
                zones=[{"card": "Evoke Adept", "zone": "graveyard"}],
            ),
            cast(0, "Evoke Adept"),
            resolve(times=2),
            expect(
                life=[26, 20],
                stack=[],
                battlefield=[{"name": "Evoke Adept", "count": 1}],
            ),
        ],
    ),
    scenario(
        "keyword-entwine",
        ["702.42a", "700"],
        "A modal spell whose controller chooses one mode does only that. Cast with its "
        "entwine cost paid, every mode is chosen, and the spell does all of them.",
        [seat(["Mountain"] * 6, ["Entwine Lesson", "Entwine Lesson"]), seat()],
        [
            cast(0, "Entwine Lesson", "no", {"number": 1}),
            resolve(),
            expect(life=[22, 20]),
            cast(0, "Entwine Lesson", "yes", target("player 1")),
            expect(battlefield=[{"name": "Mountain", "count": 6, "tapped": True}]),
            resolve(),
            expect(life=[24, 18]),
        ],
    ),
    scenario(
        "keyword-affinity",
        ["702.41a", "601.2f"],
        "A spell with affinity for artifacts costs {1} less to cast for each artifact "
        "its controller controls. An opponent's artifacts do not count, and the first "
        "creature cast counts toward the second.",
        [
            seat(
                ["Prodding Rod", "Artifact Adept", "Island", "Island", "Island"],
                ["Affinity Adept", "Affinity Adept"],
            ),
            seat(["Prodding Rod"]),
        ],
        [
            cast(0, "Affinity Adept"),
            expect(battlefield=[{"name": "Island", "count": 2, "tapped": True}]),
            resolve(),
            cast(0, "Affinity Adept"),
            expect(battlefield=[{"name": "Island", "count": 3, "tapped": True}]),
            resolve(),
            expect(battlefield=[{"name": "Affinity Adept", "count": 2}]),
        ],
    ),
    scenario(
        "keyword-fading",
        ["702.32a"],
        "A permanent with fading 2 enters with two fade counters. At the beginning of "
        "each of its controller's upkeeps one is removed; when none can be removed, it "
        "is sacrificed.",
        [seat(["Forest", "Forest", "Forest"], ["Fading Adept"]), seat()],
        [
            cast(0, "Fading Adept"),
            resolve(),
            expect(battlefield=[{"name": "Fading Adept", "counters": {"fade": 2}}]),
            begin("upkeep"),
            resolve(),
            begin("upkeep"),
            resolve(),
            expect(battlefield=[{"name": "Fading Adept", "counters": {}}]),
            begin("upkeep"),
            expect(stack=["ability of Fading Adept"]),
            resolve(),
            expect(
                absent=["Fading Adept"],
                zones=[{"card": "Fading Adept", "zone": "graveyard"}],
            ),
        ],
    ),
    scenario(
        "keyword-modular",
        ["702.43a", "603.10a"],
        "A 0/0 with modular 2 enters with two +1/+1 counters. When it dies, its "
        "controller may put as many +1/+1 counters as it had on target artifact "
        "creature: the counters it had as it died, seen after it has left.",
        [
            seat(
                ["Forest", "Forest", "Artifact Adept", "Grizzly Bears"],
                ["Modular Adept"],
            ),
            seat(["Mountain"], ["Lightning Bolt"]),
        ],
        [
            cast(0, "Modular Adept"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Modular Adept",
                        "power": 2,
                        "toughness": 2,
                        "counters": {"+1/+1": 2},
                    }
                ]
            ),
            cast(1, "Lightning Bolt", target("Modular Adept")),
            resolve(),
            expect(stack=["ability of Modular Adept"], absent=["Modular Adept"]),
            resolve("yes"),
            expect(
                battlefield=[
                    {
                        "name": "Artifact Adept",
                        "power": 3,
                        "toughness": 3,
                        "counters": {"+1/+1": 2},
                    },
                    {"name": "Grizzly Bears", "power": 2, "counters": {}},
                ]
            ),
        ],
    ),
    scenario(
        "keyword-graft",
        ["702.58a"],
        "Whenever another creature enters, a permanent with graft that has a +1/+1 "
        "counter may move one onto it. With no counter left, the ability does not "
        "trigger.",
        [
            seat(
                [
                    "Forest",
                    "Forest",
                    "Mountain",
                    {"card": "Graft Adept", "counters": {"+1/+1": 1}},
                ],
                ["Grizzly Bears", "Raging Goblin"],
            ),
            seat(),
        ],
        [
            cast(0, "Grizzly Bears"),
            resolve(),
            expect(stack=["ability of Graft Adept"]),
            resolve("yes"),
            expect(
                battlefield=[
                    {"name": "Grizzly Bears", "power": 3, "counters": {"+1/+1": 1}}
                ]
            ),
            cast(0, "Raging Goblin"),
            resolve(),
            expect(
                stack=[],
                absent=["Graft Adept"],
                battlefield=[{"name": "Raging Goblin", "power": 1}],
            ),
        ],
    ),
    scenario(
        "keyword-bloodthirst",
        ["702.54a"],
        "A creature with bloodthirst 2 enters with two +1/+1 counters if an opponent "
        "of its controller was dealt damage this turn. Damage to its controller does "
        "not count.",
        [
            seat(
                ["Mountain"] * 6,
                [
                    "Lightning Bolt",
                    "Lightning Bolt",
                    "Bloodthirst Adept",
                    "Bloodthirst Adept",
                ],
            ),
            seat(),
        ],
        [
            cast(0, "Lightning Bolt", target("player 0")),
            resolve(),
            cast(0, "Bloodthirst Adept"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Bloodthirst Adept",
                        "count": 1,
                        "power": 2,
                        "counters": {},
                    }
                ]
            ),
            cast(0, "Lightning Bolt", target("player 1")),
            resolve(),
            cast(0, "Bloodthirst Adept"),
            resolve(),
            expect(
                life=[17, 17],
                battlefield=[
                    {
                        "name": "Bloodthirst Adept",
                        "count": 1,
                        "power": 2,
                        "counters": {},
                    },
                    {
                        "name": "Bloodthirst Adept",
                        "count": 1,
                        "power": 4,
                        "counters": {"+1/+1": 2},
                    },
                ],
            ),
        ],
    ),
    scenario(
        "keyword-flanking",
        ["702.25a"],
        "Whenever a creature without flanking blocks a creature with flanking, the "
        "blocker gets -1/-1 until the end of the turn. A blocker with flanking "
        "triggers nothing.",
        [seat(["Flanking Adept"]), seat(["Grizzly Bears", "Flanking Adept"])],
        [
            begin("declare_attackers", attack("Flanking Adept (player 0)")),
            begin(
                "declare_blockers",
                block("Grizzly Bears", "Flanking Adept (player 0)"),
                block("Flanking Adept (player 1)", "Flanking Adept (player 0)"),
            ),
            expect(stack=["ability of Flanking Adept"]),
            resolve(),
            expect(
                stack=[],
                battlefield=[
                    {"name": "Grizzly Bears", "power": 1, "toughness": 1},
                    {
                        "name": "Flanking Adept",
                        "controller": 1,
                        "power": 2,
                        "toughness": 2,
                    },
                ],
            ),
        ],
    ),
    scenario(
        "keyword-rampage",
        ["702.23a"],
        "Whenever a creature with rampage 2 becomes blocked, it gets +2/+2 until the "
        "end of the turn for each creature blocking it beyond the first: three "
        "blockers make a 3/3 a 7/7.",
        [
            seat(["Rampage Adept"]),
            seat(["Grizzly Bears", "Raging Goblin", "Black Adept"]),
        ],
        [
            begin("declare_attackers", attack("Rampage Adept")),
            begin(
                "declare_blockers",
                block("Grizzly Bears", "Rampage Adept"),
                block("Raging Goblin", "Rampage Adept"),
                block("Black Adept", "Rampage Adept"),
            ),
            expect(stack=["ability of Rampage Adept"]),
            resolve(),
            expect(battlefield=[{"name": "Rampage Adept", "power": 7, "toughness": 7}]),
        ],
    ),
    scenario(
        "keyword-dredge",
        ["702.52a", "121"],
        "A card with dredge 2 in the graveyard lets its owner, about to draw, mill two "
        "cards instead and return the card to hand. The owner may decline and draw as "
        "usual.",
        [
            seat(
                graveyard=["Dredge Adept"],
                library=["Plains", "Island", "Swamp", "Mountain"],
            ),
            seat(),
        ],
        [
            begin("draw", "no"),
            expect(
                hand=[1, 0],
                library=[3, 0],
                zones=[
                    {"card": "Plains", "zone": "hand"},
                    {"card": "Dredge Adept", "zone": "graveyard"},
                ],
            ),
            begin("draw", "yes"),
            expect(
                hand=[2, 0],
                library=[1, 0],
                graveyard=[2, 0],
                zones=[
                    {"card": "Dredge Adept", "zone": "hand"},
                    {"card": "Island", "zone": "graveyard"},
                    {"card": "Swamp", "zone": "graveyard"},
                ],
            ),
        ],
    ),
    scenario(
        "keyword-dredge-short-library",
        ["702.52b"],
        "A player with fewer cards in library than the dredge number cannot dredge, "
        "and simply draws.",
        [seat(graveyard=["Dredge Adept"], library=["Plains"]), seat()],
        [
            begin("draw"),
            expect(
                hand=[1, 0],
                library=[0, 0],
                zones=[{"card": "Dredge Adept", "zone": "graveyard"}],
            ),
        ],
    ),
    scenario(
        "keyword-vanishing",
        ["702.63a"],
        "A permanent with vanishing 2 enters with two time counters, and one is "
        "removed at the beginning of each of its controller's upkeeps. Removing the "
        "last triggers a second ability, which sacrifices it as it resolves.",
        [seat(["Plains", "Plains"], ["Vanishing Adept"]), seat()],
        [
            cast(0, "Vanishing Adept"),
            resolve(),
            expect(battlefield=[{"name": "Vanishing Adept", "counters": {"time": 2}}]),
            begin("upkeep"),
            resolve(),
            expect(
                stack=[],
                battlefield=[{"name": "Vanishing Adept", "counters": {"time": 1}}],
            ),
            begin("upkeep"),
            resolve(),
            expect(
                stack=["ability of Vanishing Adept"],
                battlefield=[{"name": "Vanishing Adept", "counters": {}}],
            ),
            resolve(),
            expect(
                stack=[],
                absent=["Vanishing Adept"],
                zones=[{"card": "Vanishing Adept", "zone": "graveyard"}],
            ),
        ],
    ),
    scenario(
        "keyword-cumulative-upkeep",
        ["702.24a"],
        "At the beginning of its controller's upkeep, a permanent with cumulative "
        "upkeep {1} gets an age counter, and is sacrificed unless its controller pays "
        "{1} for each age counter on it: {1}, then {2}, then {3}, which three lands, "
        "two of them already tapped, cannot pay.",
        [seat(["Upkeep Adept", "Forest", "Forest", "Forest"]), seat()],
        [
            begin("upkeep"),
            resolve("yes"),
            expect(
                battlefield=[
                    {"name": "Upkeep Adept", "counters": {"age": 1}},
                    {"name": "Forest", "count": 1, "tapped": True},
                ]
            ),
            begin("upkeep"),
            resolve("yes"),
            expect(
                battlefield=[
                    {"name": "Upkeep Adept", "counters": {"age": 2}},
                    {"name": "Forest", "count": 3, "tapped": True},
                ]
            ),
            begin("upkeep"),
            resolve(),
            expect(
                absent=["Upkeep Adept"],
                zones=[{"card": "Upkeep Adept", "zone": "graveyard"}],
            ),
        ],
    ),
    scenario(
        "keyword-crew",
        ["702.122a", "301"],
        "A Vehicle is not a creature and cannot attack. Crewing it taps untapped "
        "creatures with total power at least its crew number, so a lone 1/1 cannot "
        "crew 3, while a 2/2 that came under its controller's control this turn can "
        "help. It is an artifact creature until the end of the turn.",
        [
            seat(
                ["Crew Wagon", "Raging Goblin", "Forest", "Forest"], ["Grizzly Bears"]
            ),
            seat(),
        ],
        [
            expect(
                cannot_attack=["Crew Wagon"],
                battlefield=[{"name": "Crew Wagon", "types": ["artifact"]}],
                cannot=[may(0, activate="Crew Wagon")],
            ),
            cast(0, "Grizzly Bears"),
            resolve(),
            activate(0, "Crew Wagon", chosen("Grizzly Bears")),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Crew Wagon",
                        "types": ["artifact", "creature"],
                        "power": 4,
                    },
                    {"name": "Grizzly Bears", "tapped": True},
                    {"name": "Raging Goblin", "tapped": True},
                ],
                can_attack=["Crew Wagon"],
            ),
            {"end_turn": {}},
            expect(battlefield=[{"name": "Crew Wagon", "types": ["artifact"]}]),
        ],
    ),
    scenario(
        "keyword-storm",
        ["702.40a", "707"],
        "When a spell with storm is cast, it is copied once for each other spell cast "
        "before it this turn, by any player. A spell cast in response to the storm "
        "ability came after it and adds no copy, and the copies are not cast, so they "
        "do not trigger storm again.",
        [
            seat(
                ["Mountain", "Mountain", "Mountain"], ["Lightning Bolt", "Storm Lesson"]
            ),
            seat(["Mountain", "Mountain"], ["Lightning Bolt", "Lightning Bolt"]),
        ],
        [
            cast(0, "Lightning Bolt", target("player 1")),
            resolve(),
            cast(1, "Lightning Bolt", target("player 0")),
            resolve(),
            cast(0, "Storm Lesson", target("player 1")),
            expect(stack=["ability of Storm Lesson", "Storm Lesson"]),
            cast(1, "Lightning Bolt", target("player 0")),
            resolve(),
            resolve("no", "no"),
            expect(
                stack=["Storm Lesson", "Storm Lesson", "Storm Lesson"], life=[14, 17]
            ),
            resolve(times=3),
            expect(stack=[], life=[14, 14], graveyard=[2, 2]),
        ],
    ),
    scenario(
        "keyword-storm-countered",
        ["702.40a", "113.7a"],
        "The storm ability is independent of its spell: when the spell is countered "
        "before the ability resolves, the ability still copies it, as it last was on "
        "the stack.",
        [
            seat(
                ["Mountain", "Mountain", "Mountain"], ["Lightning Bolt", "Storm Lesson"]
            ),
            seat(["Island", "Island"], ["Counter Lesson"]),
        ],
        [
            cast(0, "Lightning Bolt", target("player 1")),
            resolve(),
            cast(0, "Storm Lesson", target("player 1")),
            cast(1, "Counter Lesson"),
            resolve(),
            expect(stack=["ability of Storm Lesson"], graveyard=[2, 1]),
            resolve("no"),
            expect(stack=["Storm Lesson"]),
            resolve(),
            expect(stack=[], life=[20, 16]),
        ],
    ),
    scenario(
        "keyword-cascade",
        ["702.85a", "118.9"],
        "When a spell with cascade is cast, cards are exiled from the top of its "
        "controller's library until a nonland card with a lesser mana value is exiled. "
        "That card may be cast without paying its mana cost, ahead of the spell, and "
        "the other exiled cards go on the bottom of the library.",
        [
            seat(
                ["Mountain", "Mountain", "Mountain"],
                ["Cascade Lesson"],
                library=[
                    "Cascade Lesson",
                    "Mountain",
                    "Lightning Bolt",
                    "Grizzly Bears",
                ],
            ),
            seat(),
        ],
        [
            cast(0, "Cascade Lesson"),
            expect(stack=["ability of Cascade Lesson", "Cascade Lesson"]),
            resolve("yes", target("player 1")),
            expect(
                stack=["Lightning Bolt", "Cascade Lesson"],
                library=[3, 0],
                zones=[
                    {"card": "Cascade Lesson", "zone": "library"},
                    {"card": "Mountain", "zone": "library"},
                ],
            ),
            resolve(times=2),
            expect(stack=[], life=[22, 17], graveyard=[2, 0]),
        ],
    ),
    scenario(
        "keyword-discover",
        ["701.57a"],
        "To discover 2 is to exile cards from the top of the library until a nonland "
        "card with mana value 2 or less is exiled, and to cast it without paying its "
        "mana cost or put it into the hand; the other exiled cards go on the bottom of "
        "the library.",
        [
            seat(
                ["Forest", "Forest", "Forest"],
                ["Discovery Lesson"],
                library=["Forest", "Grizzly Bears", "Lightning Bolt"],
            ),
            seat(),
        ],
        [
            cast(0, "Discovery Lesson"),
            resolve("no"),
            expect(
                stack=[],
                hand=[1, 0],
                library=[2, 0],
                zones=[{"card": "Grizzly Bears", "zone": "hand"}],
            ),
        ],
    ),
    scenario(
        "cast-without-paying-its-mana-cost",
        ["701.5a", "118.9", "601.2"],
        "An effect that casts a card without paying its mana cost casts it from where "
        "it is as the effect resolves: an instant from a graveyard, its target chosen "
        "then, and it resolves after the spell that cast it.",
        [
            seat(["Island", "Island"], ["Rerun Lesson"], graveyard=["Lightning Bolt"]),
            seat(),
        ],
        [
            cast(0, "Rerun Lesson"),
            resolve(target("player 1")),
            expect(stack=["Lightning Bolt"], graveyard=[1, 0]),
            resolve(),
            expect(stack=[], life=[20, 17], graveyard=[2, 0]),
        ],
    ),
    scenario(
        "keyword-changeling",
        ["702.73a", "205.3m"],
        "A creature with changeling is every creature type, so an effect that gives "
        "Spirits +1/+1 gives it +1/+1, and not a Bear.",
        [seat(["Changeling Adept", "Grizzly Bears", "Spirit Banner"]), seat()],
        [
            expect(
                battlefield=[
                    {"name": "Changeling Adept", "power": 3, "toughness": 3},
                    {"name": "Grizzly Bears", "power": 2, "toughness": 2},
                ]
            )
        ],
    ),
    scenario(
        "keyword-devoid",
        ["702.114a", "105.2c"],
        "A creature with devoid is colourless whatever its mana cost, so a spell that "
        "destroys a black creature has no target.",
        [seat(["Plains", "Plains"], ["Black Bane"]), seat(["Devoid Adept"])],
        [
            expect(
                battlefield=[{"name": "Devoid Adept", "colours": []}],
                cannot=[may(0, cast="Black Bane")],
            )
        ],
    ),
    scenario(
        "keyword-soulshift",
        ["702.46a"],
        "When a creature with soulshift 3 dies, its controller may return a Spirit "
        "card with mana value 3 or less from their graveyard to their hand: the 2 "
        "Spirit, not the 5 Spirit or the Bear.",
        [
            seat(
                ["Soulshift Adept"],
                graveyard=["High Spirit", "Grizzly Bears", "Spirit Adept"],
            ),
            seat(["Mountain"], ["Lightning Bolt"]),
        ],
        [
            cast(1, "Lightning Bolt", target("Soulshift Adept")),
            resolve(),
            expect(stack=["ability of Soulshift Adept"]),
            resolve("yes"),
            expect(
                hand=[1, 0],
                zones=[held("Spirit Adept", "hand"), held("High Spirit", "graveyard")],
            ),
        ],
    ),
    scenario(
        "keyword-transmute",
        ["702.53a"],
        "Transmute is activated from the hand at the time a sorcery could be cast, "
        "discarding the card: its controller searches for a card with the same mana "
        "value and puts it into their hand.",
        [
            seat(
                ["Island", "Island", "Island"],
                ["Transmute Lesson"],
                library=["Lightning Bolt", "Grizzly Bears", "Stout Adept"],
            ),
            seat(),
        ],
        [
            activate(0, "Transmute Lesson"),
            expect(zones=[held("Transmute Lesson", "graveyard")]),
            resolve(chosen("Grizzly Bears")),
            expect(hand=[1, 0], library=[2, 0], zones=[held("Grizzly Bears", "hand")]),
        ],
    ),
    scenario(
        "keyword-transfigure",
        ["702.71a"],
        "Transfigure sacrifices the creature to search for a creature card with the "
        "same mana value, which is put onto the battlefield.",
        [
            seat(
                ["Swamp", "Swamp", "Swamp", "Transfigure Adept"],
                library=["Grizzly Bears", "Stout Adept", "Lightning Bolt"],
            ),
            seat(),
        ],
        [
            activate(0, "Transfigure Adept"),
            resolve(chosen("Stout Adept")),
            expect(
                absent=["Transfigure Adept"],
                battlefield=[{"name": "Stout Adept", "controller": 0}],
                library=[2, 0],
            ),
        ],
    ),
    scenario(
        "keyword-recover",
        ["702.59a"],
        "When a creature is put into its owner's graveyard from the battlefield, each "
        "card with recover in that graveyard triggers: its owner may pay the cost to "
        "return it to their hand, and otherwise it is exiled: here the second cannot "
        "be paid for, so it is exiled without its owner being asked.",
        [
            seat(
                ["Grizzly Bears", "Swamp", "Swamp"],
                graveyard=["Recover Lesson", "Recover Lesson"],
            ),
            seat(["Mountain"], ["Lightning Bolt"]),
        ],
        [
            cast(1, "Lightning Bolt", target("Grizzly Bears")),
            resolve(),
            expect(stack=["ability of Recover Lesson", "ability of Recover Lesson"]),
            resolve("yes"),
            resolve(),
            expect(
                stack=[],
                zones=[held("Recover Lesson", "hand"), held("Recover Lesson", "exile")],
                battlefield=[{"name": "Swamp", "count": 2, "tapped": True}],
            ),
        ],
    ),
    scenario(
        "keyword-reinforce",
        ["702.77a"],
        "Reinforce is activated from the hand at any time its controller has priority, "
        "discarding the card, and puts its number of +1/+1 counters on the target "
        "creature.",
        [seat(["Grizzly Bears", "Plains", "Plains"], ["Reinforce Adept"]), seat()],
        [
            activate(0, "Reinforce Adept"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Grizzly Bears",
                        "power": 4,
                        "toughness": 4,
                        "counters": {"+1/+1": 2},
                    }
                ],
                zones=[held("Reinforce Adept", "graveyard")],
            ),
        ],
        active=1,
    ),
    scenario(
        "keyword-absorb",
        ["702.64a", "702.64b"],
        "Absorb 2 prevents 2 of the damage each time a source would deal damage to the "
        "creature: two spells that each deal 3 leave 2 damage marked.",
        [
            seat(["Absorb Adept"]),
            seat(["Mountain", "Mountain"], ["Lightning Bolt", "Lightning Bolt"]),
        ],
        [
            cast(1, "Lightning Bolt", target("Absorb Adept")),
            resolve(),
            expect(battlefield=[{"name": "Absorb Adept", "damage": 1}]),
            cast(1, "Lightning Bolt", target("Absorb Adept")),
            resolve(),
            expect(battlefield=[{"name": "Absorb Adept", "damage": 2}]),
        ],
        active=1,
    ),
    scenario(
        "keyword-conspire",
        ["702.78a"],
        "Its caster may tap two untapped creatures they control that each share a "
        "colour with a spell with conspire as it is cast, and a copy of the spell is "
        "made. A green creature cannot be tapped for a red spell.",
        [
            seat(
                [
                    "Raging Goblin",
                    "Raging Goblin",
                    "Grizzly Bears",
                    "Mountain",
                    "Mountain",
                ],
                ["Conspire Lesson"],
            ),
            seat(),
        ],
        [
            cast(
                0, "Conspire Lesson", "yes", target("player 1"), chosen("Raging Goblin")
            ),
            expect(
                stack=["ability of Conspire Lesson", "Conspire Lesson"],
                battlefield=[
                    {"name": "Raging Goblin", "count": 2, "tapped": True},
                    {"name": "Grizzly Bears", "tapped": False},
                ],
            ),
            resolve("no"),
            resolve(times=2),
            expect(life=[20, 16], stack=[]),
        ],
    ),
    scenario(
        "keyword-champion",
        ["702.72a", "702.72b", "607.2a"],
        "When a creature with champion enters, its controller sacrifices it unless "
        "they exile another creature they control. When the champion leaves the "
        "battlefield, the exiled card returns.",
        [
            seat(
                [
                    "Grizzly Bears",
                    "Plains",
                    "Plains",
                    "Plains",
                    "Plains",
                    "Plains",
                    "Plains",
                ],
                ["Champion Adept", "Champion Adept"],
            ),
            seat(["Swamp", "Swamp"], ["Destroy Lesson"]),
        ],
        [
            cast(0, "Champion Adept"),
            resolve(),
            resolve("no"),
            expect(absent=["Champion Adept"], stack=["ability of Champion Adept"]),
            resolve(),
            expect(stack=[], battlefield=[{"name": "Grizzly Bears"}]),
            cast(0, "Champion Adept"),
            resolve(),
            resolve("yes"),
            expect(absent=["Grizzly Bears"], zones=[held("Grizzly Bears", "exile")]),
            cast(1, "Destroy Lesson"),
            resolve(),
            expect(stack=["ability of Champion Adept"]),
            resolve(),
            expect(
                absent=["Champion Adept"],
                battlefield=[{"name": "Grizzly Bears", "controller": 0}],
            ),
        ],
    ),
    scenario(
        "keyword-support",
        ["701.41a"],
        "Support 2 on a permanent puts a +1/+1 counter on each of up to two other "
        "target creatures, and on an instant, on each of up to two target creatures.",
        [
            seat(
                [
                    "Grizzly Bears",
                    "Raging Goblin",
                    "Plains",
                    "Plains",
                    "Plains",
                    "Forest",
                ],
                ["Support Adept", "Support Lesson"],
            ),
            seat(),
        ],
        [
            cast(0, "Support Adept"),
            resolve(target("Grizzly Bears"), target("Raging Goblin")),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Grizzly Bears", "counters": {"+1/+1": 1}},
                    {"name": "Raging Goblin", "counters": {"+1/+1": 1}},
                    {"name": "Support Adept", "counters": {}},
                ]
            ),
            cast(0, "Support Lesson", target("Support Adept"), "no"),
            resolve(),
            expect(battlefield=[{"name": "Support Adept", "counters": {"+1/+1": 1}}]),
        ],
    ),
    scenario(
        "keyword-triple",
        ["701.11a", "701.11b"],
        "To triple a creature's power is to give it +X/+0, where X is twice its power "
        "as the effect begins: a 2/2 becomes a 6/2 until the end of the turn.",
        [seat(["Grizzly Bears", "Mountain"], ["Triple Lesson"]), seat()],
        [
            cast(0, "Triple Lesson"),
            resolve(),
            expect(battlefield=[{"name": "Grizzly Bears", "power": 6, "toughness": 2}]),
            end_turn(),
            expect(battlefield=[{"name": "Grizzly Bears", "power": 2, "toughness": 2}]),
        ],
    ),
    scenario(
        "keyword-convert",
        ["701.28a", "701.28c"],
        "To convert a permanent is to turn it so its other face is up, as transforming "
        "does. It is the same object, so the counter on it stays, and converting it "
        "again shows its front face.",
        [
            seat(
                [
                    {"card": "Converting Adept", "counters": {"+1/+1": 1}},
                    "Mountain",
                    "Mountain",
                    "Mountain",
                    "Mountain",
                ]
            ),
            seat(),
        ],
        [
            activate(0, "Converting Adept"),
            resolve(),
            expect(
                absent=["Converting Adept"],
                battlefield=[
                    {
                        "name": "Converted Adept",
                        "types": ["artifact"],
                        "counters": {"+1/+1": 1},
                    }
                ],
            ),
            activate(0, "Converted Adept"),
            resolve(),
            expect(
                battlefield=[{"name": "Converting Adept", "power": 3, "toughness": 3}]
            ),
        ],
    ),
    scenario(
        "keyword-suspect",
        ["701.60a", "701.60c"],
        "A suspected creature has menace and cannot block, from turn to turn, until it "
        "leaves the battlefield.",
        [
            seat(["Swamp", "Swamp"], ["Suspect Lesson"]),
            seat(["Grizzly Bears", "Raging Goblin"]),
        ],
        [
            cast(0, "Suspect Lesson", target("Grizzly Bears")),
            resolve(),
            end_turn(),
            expect(
                battlefield=[
                    {"name": "Grizzly Bears", "keywords": ["menace", "can't block"]}
                ],
                cannot_block=[pair("Grizzly Bears", "Raging Goblin")],
                can_block=[pair("Raging Goblin", "Grizzly Bears")],
            ),
        ],
    ),
    scenario(
        "keyword-forage",
        ["701.61a"],
        "To forage is to exile three cards from one's graveyard or to sacrifice a "
        "Food. A cost of foraging may be paid either way, and with neither it cannot "
        "be paid.",
        [
            seat(
                ["Forage Adept", "Food"],
                graveyard=["Lightning Bolt", "Giant Growth", "Island"],
            ),
            seat(),
        ],
        [
            activate(
                0, "Forage Adept", chosen("Lightning Bolt"), chosen("Giant Growth")
            ),
            resolve(),
            expect(
                graveyard=[0, 0],
                battlefield=[{"name": "Forage Adept", "counters": {"+1/+1": 1}}],
            ),
            activate(0, "Forage Adept"),
            resolve(),
            expect(
                absent=["Food"],
                battlefield=[{"name": "Forage Adept", "counters": {"+1/+1": 2}}],
            ),
            expect(cannot=[may(0, activate="Forage Adept")]),
        ],
    ),
]
