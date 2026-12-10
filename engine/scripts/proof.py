"""The cards and scenarios that first proved the behaviour language."""

from helpers import (
    ANY_TARGET,
    CREATURE,
    activate,
    basic,
    cast,
    chosen,
    expect,
    kw,
    may,
    play,
    resolve,
    scenario,
    seat,
    spell,
    static,
    tap_for,
    target,
)

FORESTS = {"count": {"subtypes": ["forest"], "controller": "you"}}

CARDS = [
    basic("Plains"),
    basic("Island"),
    basic("Swamp"),
    basic("Mountain"),
    basic("Forest"),
    dict(
        name="Crystal Vein",
        type="Land",
        types=["land"],
        abilities=[tap_for("{C}"), tap_for("{C}{C}", sacrifice="this")],
    ),
    dict(
        name="Urborg, Tomb of Yawgmoth",
        type="Legendary Land",
        supertypes=["legendary"],
        types=["land"],
        abilities=[
            static(
                {
                    "continuous": {
                        "affects": {"each": {"types": ["land"]}},
                        "modify": [{"add_subtypes": ["swamp"]}],
                    }
                }
            )
        ],
    ),
    dict(
        name="Grizzly Bears",
        type="Creature — Bear",
        cost="{1}{G}",
        types=["creature"],
        subtypes=["bear"],
        power=2,
        toughness=2,
    ),
    dict(
        name="Raging Goblin",
        type="Creature — Goblin Berserker",
        cost="{R}",
        types=["creature"],
        subtypes=["goblin", "berserker"],
        power=1,
        toughness=1,
        abilities=[kw("haste")],
    ),
    dict(
        name="Llanowar Elves",
        type="Creature — Elf Druid",
        cost="{G}",
        types=["creature"],
        subtypes=["elf", "druid"],
        power=1,
        toughness=1,
        abilities=[tap_for("{G}")],
    ),
    dict(
        name="Lotus Petal",
        type="Artifact",
        cost="{0}",
        types=["artifact"],
        abilities=[tap_for("{any}", sacrifice="this")],
    ),
    dict(
        name="Lightning Bolt",
        type="Instant",
        cost="{R}",
        types=["instant"],
        abilities=[
            spell([ANY_TARGET], [{"damage": {"amount": 3, "to": {"target": 0}}}])
        ],
    ),
    dict(
        name="Giant Growth",
        type="Instant",
        cost="{G}",
        types=["instant"],
        abilities=[
            spell(
                [CREATURE],
                [
                    {
                        "continuous": {
                            "affects": {"target": 0},
                            "modify": [{"add_power_toughness": [3, 3]}],
                        }
                    }
                ],
            )
        ],
    ),
    dict(
        name="Disenchant",
        type="Instant",
        cost="{1}{W}",
        types=["instant"],
        abilities=[
            spell(
                [{"objects": {"types": ["artifact", "enchantment"]}}],
                [{"destroy": {"what": {"target": 0}}}],
            )
        ],
    ),
    dict(
        name="Cremate",
        type="Instant",
        cost="{B}",
        types=["instant"],
        abilities=[
            spell(
                [{"objects": {"zone": "graveyard"}}],
                [{"exile": {"what": {"target": 0}}}, {"draw": {}}],
            )
        ],
    ),
    dict(
        name="Raise the Alarm",
        type="Instant",
        cost="{1}{W}",
        types=["instant"],
        abilities=[
            spell(
                [],
                [
                    {
                        "create_tokens": {
                            "count": 2,
                            "token": {
                                "name": "Soldier",
                                "colours": ["white"],
                                "types": ["creature"],
                                "subtypes": ["soldier"],
                                "power": 1,
                                "toughness": 1,
                            },
                        }
                    }
                ],
            )
        ],
    ),
    dict(
        name="Parallel Lives",
        type="Enchantment",
        cost="{3}{G}",
        types=["enchantment"],
        abilities=[
            static(
                {
                    "replacement": {
                        "event": {"tokens": {"controller": "you"}},
                        "with": {"times": 2},
                    }
                }
            )
        ],
    ),
    dict(
        name="Furnace of Rath",
        type="Enchantment",
        cost="{1}{R}{R}{R}",
        types=["enchantment"],
        abilities=[
            static({"replacement": {"event": {"damage": {}}, "with": {"times": 2}}})
        ],
    ),
    dict(
        name="Benevolent Unicorn",
        type="Creature — Unicorn",
        cost="{1}{W}",
        types=["creature"],
        subtypes=["unicorn"],
        power=1,
        toughness=2,
        abilities=[
            static(
                {
                    "replacement": {
                        "event": {"damage": {"source": {"zone": "stack"}}},
                        "with": {"plus": -1},
                    }
                }
            )
        ],
    ),
    dict(
        name="Blood Moon",
        type="Enchantment",
        cost="{2}{R}",
        types=["enchantment"],
        abilities=[
            static(
                {
                    "continuous": {
                        "affects": {
                            "each": {"types": ["land"], "not_supertypes": ["basic"]}
                        },
                        "modify": [{"set_land_types": ["mountain"]}],
                    }
                }
            )
        ],
    ),
    dict(
        name="Clone",
        type="Creature — Shapeshifter",
        cost="{3}{U}",
        types=["creature"],
        subtypes=["shapeshifter"],
        power=0,
        toughness=0,
        abilities=[
            static(
                {
                    "replacement": {
                        "event": {"move": {"what": "this", "to": "battlefield"}},
                        "with": {"copy_of": {"filter": {"types": ["creature"]}}},
                    }
                }
            )
        ],
    ),
    dict(
        name="Dungrove Elder",
        type="Creature — Treefolk",
        cost="{2}{G}",
        types=["creature"],
        subtypes=["treefolk"],
        abilities=[
            kw("hexproof"),
            static(
                {
                    "continuous": {
                        "affects": "this",
                        "modify": [{"define_power_toughness": [FORESTS, FORESTS]}],
                    }
                },
                characteristic_defining=True,
            ),
        ],
    ),
    dict(
        name="Oblivion Ring",
        type="Enchantment",
        cost="{2}{W}",
        types=["enchantment"],
        abilities=[
            {
                "kind": "triggered",
                "when": {"moves": {"what": "this", "to": "battlefield"}},
                "targets": [{"objects": {"not_types": ["land"], "other": True}}],
                "effects": [{"exile": {"what": {"target": 0}, "link": "ring"}}],
            },
            {
                "kind": "triggered",
                "when": {"moves": {"what": "this", "from": "battlefield"}},
                "effects": [
                    {"return": {"what": {"linked": "ring"}, "to": "battlefield"}}
                ],
            },
        ],
    ),
    dict(
        name="Young Wolf",
        type="Creature — Wolf",
        cost="{G}",
        types=["creature"],
        subtypes=["wolf"],
        power=1,
        toughness=1,
        abilities=[
            {
                "kind": "triggered",
                "when": {
                    "moves": {"what": "this", "from": "battlefield", "to": "graveyard"}
                },
                "condition": {
                    "counters": {"of": "this", "counter": "+1/+1", "at_most": 0}
                },
                "effects": [
                    {
                        "return": {
                            "what": "this",
                            "to": "battlefield",
                            "counters": {"+1/+1": 1},
                        }
                    }
                ],
            }
        ],
    ),
    dict(
        name="Sudden Shock",
        type="Instant",
        cost="{1}{R}",
        types=["instant"],
        abilities=[
            static("no_spells_or_abilities", zone="stack"),
            spell([ANY_TARGET], [{"damage": {"amount": 2, "to": {"target": 0}}}]),
        ],
    ),
    dict(
        name="Guttersnipe",
        type="Creature — Goblin Shaman",
        cost="{2}{R}",
        types=["creature"],
        subtypes=["goblin", "shaman"],
        power=2,
        toughness=2,
        abilities=[
            {
                "kind": "triggered",
                "when": {
                    "casts": {"who": "you", "what": {"types": ["instant", "sorcery"]}}
                },
                "effects": [{"damage": {"amount": 2, "to": "opponents"}}],
            }
        ],
    ),
    dict(
        name="Prodigal Pyromancer",
        type="Creature — Human Wizard",
        cost="{2}{R}",
        types=["creature"],
        subtypes=["human", "wizard"],
        power=1,
        toughness=1,
        abilities=[
            {
                "kind": "activated",
                "cost": {"tap": True},
                "targets": [ANY_TARGET],
                "effects": [{"damage": {"amount": 1, "to": {"target": 0}}}],
            }
        ],
    ),
    dict(
        name="Control Magic",
        type="Enchantment — Aura",
        cost="{2}{U}{U}",
        types=["enchantment"],
        subtypes=["aura"],
        abilities=[
            {"kind": "enchant", "target": CREATURE},
            static(
                {"continuous": {"affects": "attached", "modify": [{"control": "you"}]}}
            ),
        ],
    ),
    dict(
        name="Threaten",
        type="Sorcery",
        cost="{2}{R}",
        types=["sorcery"],
        abilities=[
            spell(
                [CREATURE],
                [
                    {"untap": {"what": {"target": 0}}},
                    {
                        "continuous": {
                            "affects": {"target": 0},
                            "modify": [{"control": "you"}, {"gain": [kw("haste")]}],
                        }
                    },
                ],
            )
        ],
    ),
    dict(
        name="Rite of Oblivion",
        type="Sorcery",
        cost="{W}{B}",
        types=["sorcery"],
        abilities=[
            {
                "kind": "additional_cost",
                "name": "sacrifice",
                "cost": {"sacrifice": {"choose": {"not_types": ["land"]}}},
            },
            spell(
                [{"objects": {"not_types": ["land"]}}],
                [{"exile": {"what": {"target": 0}}}],
            ),
            {
                "kind": "alternative_cost",
                "name": "flashback",
                "cost": {"mana": "{2}{W}{B}"},
                "from": "graveyard",
            },
            static(
                {
                    "replacement": {
                        "event": {"move": {"what": "this", "from": "stack"}},
                        "with": {"zone": "exile"},
                    }
                },
                zone="stack",
                condition={"cast_with": "flashback"},
            ),
        ],
    ),
    dict(
        name="Sphere of Resistance",
        type="Artifact",
        cost="{2}",
        types=["artifact"],
        abilities=[static({"cost_increase": {"spells": {}, "mana": "{1}"}})],
    ),
    dict(
        name="Kaervek the Merciless",
        type="Legendary Creature — Human Shaman",
        cost="{5}{B}{R}",
        supertypes=["legendary"],
        types=["creature"],
        subtypes=["human", "shaman"],
        power=5,
        toughness=4,
        abilities=[
            {
                "kind": "triggered",
                "when": {"casts": {"who": "opponent"}},
                "targets": [ANY_TARGET],
                "effects": [
                    {
                        "damage": {
                            "amount": {"mana_value": "event_object"},
                            "to": {"target": 0},
                        }
                    }
                ],
            }
        ],
    ),
]

BEARS_WITH_COUNTER = {"card": "Grizzly Bears", "counters": {"+1/+1": 1}}

SCENARIOS = [
    scenario(
        "two-damage-doublers",
        ["614.5", "616.1"],
        "Two effects each double damage. Each applies once to the event, so 3 damage "
        "becomes 12: neither is asked again about the damage the other has already "
        "doubled.",
        [
            seat(
                ["Mountain", "Furnace of Rath", "Furnace of Rath"], ["Lightning Bolt"]
            ),
            seat(),
        ],
        [
            cast(0, "Lightning Bolt", target("player 1")),
            resolve(chosen("Furnace of Rath")),
            expect(life=[20, 8], stack=[]),
        ],
    ),
    scenario(
        "replacement-modifies-replacement",
        ["616.1", "616.1e", "616.1f"],
        "One effect doubles damage and another takes 1 from a spell's damage. The "
        "player being dealt the damage chooses which applies first, and the other then "
        "applies to what the first made of it: 3 damage becomes 4 when 1 is taken off "
        "first, and 5 when it is doubled first.",
        [
            seat(
                ["Mountain", "Mountain", "Furnace of Rath"],
                ["Lightning Bolt", "Lightning Bolt"],
            ),
            seat(["Benevolent Unicorn"]),
        ],
        [
            cast(0, "Lightning Bolt", target("player 1")),
            resolve(chosen("Benevolent Unicorn")),
            expect(life=[20, 16]),
            cast(0, "Lightning Bolt", target("player 1")),
            resolve(chosen("Furnace of Rath")),
            expect(life=[20, 11]),
        ],
    ),
    scenario(
        "two-token-doublers",
        ["614.5", "616.1"],
        "Two effects each double the tokens a player would create, so two tokens "
        "become eight.",
        [
            seat(
                ["Plains", "Plains", "Parallel Lives", "Parallel Lives"],
                ["Raise the Alarm"],
            ),
            seat(),
        ],
        [
            cast(0, "Raise the Alarm"),
            resolve(chosen("Parallel Lives")),
            expect(
                battlefield=[
                    {
                        "name": "Soldier",
                        "count": 8,
                        "controller": 0,
                        "power": 1,
                        "toughness": 1,
                    }
                ]
            ),
        ],
    ),
    scenario(
        "layer-dependency",
        ["613.1d", "613.8a", "613.8b", "305.7"],
        "One effect makes every land a Swamp as well; a newer one makes nonbasic lands "
        "Mountains. Both change types, and by age the older would apply first. But the "
        "newer effect takes away the ability that makes the older one, so the older "
        "depends on it and waits: the land that made every land a Swamp is a Mountain "
        "with one mana ability, and no land is a Swamp.",
        [
            seat(
                [
                    "Urborg, Tomb of Yawgmoth",
                    "Forest",
                    "Crystal Vein",
                    "Mountain",
                    "Mountain",
                    "Mountain",
                ],
                ["Blood Moon"],
            ),
            seat(["Island"]),
        ],
        [
            expect(
                battlefield=[
                    {
                        "name": "Urborg, Tomb of Yawgmoth",
                        "subtypes": ["swamp"],
                        "abilities": 2,
                    },
                    {"name": "Forest", "subtypes": ["forest", "swamp"], "abilities": 2},
                    {"name": "Crystal Vein", "subtypes": ["swamp"], "abilities": 3},
                    {
                        "name": "Island",
                        "controller": 1,
                        "subtypes": ["island", "swamp"],
                        "abilities": 2,
                    },
                ]
            ),
            cast(0, "Blood Moon"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Urborg, Tomb of Yawgmoth",
                        "subtypes": ["mountain"],
                        "abilities": 1,
                    },
                    {"name": "Forest", "subtypes": ["forest"], "abilities": 1},
                    {"name": "Crystal Vein", "subtypes": ["mountain"], "abilities": 1},
                    {
                        "name": "Island",
                        "controller": 1,
                        "subtypes": ["island"],
                        "abilities": 1,
                    },
                ]
            ),
        ],
    ),
    scenario(
        "layer-dependency-newer-first",
        ["613.8a", "613.8b", "305.7"],
        "The same two effects with their ages the other way round come to the same "
        "game: the land that would make every land a Swamp enters as a Mountain "
        "without that ability.",
        [
            seat(["Blood Moon", "Forest"], ["Urborg, Tomb of Yawgmoth"]),
            seat(["Island"]),
        ],
        [
            play(0, "Urborg, Tomb of Yawgmoth"),
            expect(
                battlefield=[
                    {
                        "name": "Urborg, Tomb of Yawgmoth",
                        "subtypes": ["mountain"],
                        "abilities": 1,
                    },
                    {"name": "Forest", "subtypes": ["forest"], "abilities": 1},
                    {
                        "name": "Island",
                        "controller": 1,
                        "subtypes": ["island"],
                        "abilities": 1,
                    },
                ]
            ),
        ],
    ),
    scenario(
        "copy-with-characteristic-defining-ability",
        ["707.2", "604.3", "613.4a", "702.11b", "208.2a"],
        "A creature enters as a copy of a creature whose power and toughness are the "
        "number of Forests its controller controls. The copy has the ability, counted "
        "for its own controller: 2/2 with two Forests. The counter on the original and "
        "the effect that made it larger are not copied. The original has hexproof, "
        "which stops an opponent's spell from targeting it and does not stop a copy, "
        "which targets nothing.",
        [
            seat(
                ["Island", "Island", "Island", "Island", "Forest", "Forest"],
                ["Clone", "Giant Growth"],
            ),
            seat(
                [
                    {"card": "Dungrove Elder", "counters": {"+1/+1": 1}},
                    "Forest",
                    "Forest",
                    "Forest",
                ],
                ["Giant Growth"],
            ),
        ],
        [
            expect(
                battlefield=[
                    {
                        "name": "Dungrove Elder",
                        "controller": 1,
                        "power": 4,
                        "toughness": 4,
                    }
                ],
                cannot=[may(0, cast="Giant Growth")],
            ),
            cast(1, "Giant Growth"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Dungrove Elder",
                        "controller": 1,
                        "power": 7,
                        "toughness": 7,
                    }
                ]
            ),
            cast(0, "Clone"),
            resolve(chosen("Dungrove Elder")),
            expect(
                battlefield=[
                    {
                        "name": "Dungrove Elder",
                        "count": 1,
                        "controller": 0,
                        "power": 2,
                        "toughness": 2,
                        "subtypes": ["treefolk"],
                        "abilities": 2,
                        "counters": {},
                    },
                    {
                        "name": "Dungrove Elder",
                        "count": 1,
                        "controller": 1,
                        "power": 7,
                        "toughness": 7,
                        "counters": {"+1/+1": 1},
                    },
                ],
                absent=["Clone"],
                can=[may(0, cast="Giant Growth")],
            ),
        ],
    ),
    scenario(
        "exile-until-it-leaves",
        ["603.6a", "607.2a", "603.10a", "400.7", "403.4"],
        "A permanent exiles another when it enters and returns the exiled card when it "
        "leaves. The second ability finds the card the first exiled. The card comes "
        "back as a new object, under its owner's control and without the counter it "
        "had.",
        [
            seat(["Plains", "Plains", "Plains"], ["Oblivion Ring"]),
            seat([BEARS_WITH_COUNTER, "Plains", "Plains"], ["Disenchant"]),
        ],
        [
            cast(0, "Oblivion Ring"),
            resolve(),
            expect(stack=["ability of Oblivion Ring"]),
            resolve(),
            expect(
                zones=[{"card": "Grizzly Bears", "zone": "exile"}],
                absent=["Grizzly Bears"],
            ),
            cast(1, "Disenchant"),
            resolve(),
            expect(
                stack=["ability of Oblivion Ring"],
                zones=[{"card": "Oblivion Ring", "zone": "graveyard"}],
            ),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Grizzly Bears",
                        "controller": 1,
                        "power": 2,
                        "toughness": 2,
                        "counters": {},
                    }
                ],
                stack=[],
            ),
        ],
    ),
    scenario(
        "exile-source-removed-in-response",
        ["603.3b", "405.5", "607.2a"],
        "The same permanent is destroyed while its first ability is still on the "
        "stack. Its second ability goes on the stack above the first, resolves first, "
        "and returns nothing, since nothing has been exiled yet. The first then exiles "
        "its target, and nothing will return it.",
        [
            seat(["Plains", "Plains", "Plains"], ["Oblivion Ring"]),
            seat(["Grizzly Bears", "Plains", "Plains"], ["Disenchant"]),
        ],
        [
            cast(0, "Oblivion Ring"),
            resolve(),
            cast(1, "Disenchant"),
            resolve(),
            expect(
                stack=["ability of Oblivion Ring", "ability of Oblivion Ring"],
                zones=[{"card": "Oblivion Ring", "zone": "graveyard"}],
            ),
            resolve(),
            expect(battlefield=[{"name": "Grizzly Bears", "count": 1}]),
            resolve(),
            expect(
                zones=[{"card": "Grizzly Bears", "zone": "exile"}],
                absent=["Grizzly Bears"],
                stack=[],
            ),
        ],
    ),
    scenario(
        "undying",
        ["702.93a", "603.4", "603.10a", "400.7"],
        "A creature that dies with no +1/+1 counter on it returns with one. The "
        "ability looks at the creature as it last was on the battlefield. The creature "
        "that returns is a new object: it has a counter now, so when it dies again it "
        "does not return.",
        [
            seat(["Young Wolf"]),
            seat(["Mountain", "Mountain"], ["Lightning Bolt", "Lightning Bolt"]),
        ],
        [
            cast(1, "Lightning Bolt", target("Young Wolf")),
            resolve(),
            expect(
                stack=["ability of Young Wolf"],
                zones=[{"card": "Young Wolf", "zone": "graveyard"}],
            ),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Young Wolf",
                        "controller": 0,
                        "power": 2,
                        "toughness": 2,
                        "counters": {"+1/+1": 1},
                    }
                ]
            ),
            cast(1, "Lightning Bolt", target("Young Wolf")),
            resolve(),
            expect(
                stack=[],
                zones=[{"card": "Young Wolf", "zone": "graveyard"}],
                absent=["Young Wolf"],
            ),
        ],
        active=1,
    ),
    scenario(
        "undying-card-moved-in-response",
        ["400.7", "702.93a"],
        "The card is exiled from the graveyard while the ability that would return it "
        "is on the stack. In exile it is a new object the ability does not know, so it "
        "stays there.",
        [
            seat(["Young Wolf"]),
            seat(
                ["Mountain", "Swamp"], ["Lightning Bolt", "Cremate"], library=["Forest"]
            ),
        ],
        [
            cast(1, "Lightning Bolt", target("Young Wolf")),
            resolve(),
            expect(stack=["ability of Young Wolf"]),
            cast(1, "Cremate", target("Young Wolf")),
            resolve(),
            expect(zones=[{"card": "Young Wolf", "zone": "exile"}]),
            resolve(),
            expect(
                zones=[{"card": "Young Wolf", "zone": "exile"}],
                absent=["Young Wolf"],
                stack=[],
            ),
        ],
        active=1,
    ),
    scenario(
        "mana-ability-during-payment",
        ["601.2g", "601.2h", "605.3a", "605.3b"],
        "A player with no mana in the pool casts a spell and, while paying for it, "
        "activates two mana abilities, one of them by sacrificing its source. Mana "
        "abilities do not use the stack: the spell is the only thing on it.",
        [seat(["Llanowar Elves", "Lotus Petal"], ["Grizzly Bears"]), seat()],
        [
            expect(can=[may(0, cast="Grizzly Bears")], pool=[0, 0]),
            cast(
                0,
                "Grizzly Bears",
                {"tap": "Llanowar Elves"},
                {"tap": "Lotus Petal"},
                {"colour": "R"},
            ),
            expect(
                stack=["Grizzly Bears"],
                pool=[0, 0],
                battlefield=[{"name": "Llanowar Elves", "tapped": True}],
                zones=[{"card": "Lotus Petal", "zone": "graveyard"}],
                absent=["Lotus Petal"],
            ),
        ],
    ),
    scenario(
        "split-second",
        ["702.61a", "702.61b"],
        "While a spell with split second is on the stack, no player may cast a spell "
        "or activate an ability that is not a mana ability. Mana abilities may still "
        "be activated, and an ability that triggers still goes on the stack, above the "
        "spell.",
        [
            seat(["Mountain", "Mountain", "Guttersnipe"], ["Sudden Shock"]),
            seat(["Forest", "Llanowar Elves", "Prodigal Pyromancer"], ["Giant Growth"]),
        ],
        [
            expect(
                can=[
                    may(1, cast="Giant Growth"),
                    may(1, activate="Prodigal Pyromancer"),
                ]
            ),
            cast(0, "Sudden Shock", target("Prodigal Pyromancer")),
            expect(
                stack=["ability of Guttersnipe", "Sudden Shock"],
                cannot=[
                    may(1, cast="Giant Growth"),
                    may(1, activate="Prodigal Pyromancer"),
                ],
                can=[may(1, activate="Llanowar Elves"), may(1, activate="Forest")],
            ),
            activate(1, "Llanowar Elves"),
            expect(stack=["ability of Guttersnipe", "Sudden Shock"], pool=[0, 1]),
            resolve(),
            expect(
                life=[20, 18],
                stack=["Sudden Shock"],
                cannot=[
                    may(1, cast="Giant Growth"),
                    may(1, activate="Prodigal Pyromancer"),
                ],
            ),
            resolve(),
            expect(
                stack=[],
                absent=["Prodigal Pyromancer"],
                can=[may(1, cast="Giant Growth")],
            ),
        ],
    ),
    scenario(
        "control-by-timestamp",
        ["613.1b", "613.7"],
        "Two players each put an effect on one creature that gives them control of it. "
        "The newer effect applies last and wins. When it ends the older applies again, "
        "and when both have ended the creature's owner controls it.",
        [
            seat([{"card": "Control Magic", "attached_to": "Grizzly Bears"}]),
            seat(
                [
                    "Grizzly Bears",
                    "Island",
                    "Island",
                    "Island",
                    "Island",
                    "Plains",
                    "Plains",
                    "Plains",
                    "Plains",
                ],
                ["Control Magic", "Disenchant", "Disenchant"],
            ),
        ],
        [
            expect(battlefield=[{"name": "Grizzly Bears", "controller": 0}]),
            cast(1, "Control Magic"),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Grizzly Bears", "controller": 1},
                    {"name": "Control Magic", "count": 2},
                ]
            ),
            cast(1, "Disenchant", target("Control Magic (player 1)")),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Grizzly Bears", "controller": 0},
                    {"name": "Control Magic", "count": 1, "controller": 0},
                ]
            ),
            cast(1, "Disenchant"),
            resolve(),
            expect(
                battlefield=[{"name": "Grizzly Bears", "controller": 1}],
                absent=["Control Magic"],
            ),
        ],
        active=1,
    ),
    scenario(
        "control-until-end-of-turn",
        ["613.1b", "613.1f", "514.2"],
        "A spell untaps a creature, gives its caster control of it, and gives it "
        "haste, until the end of the turn. In the cleanup step the effect ends and the "
        "creature goes back.",
        [
            seat(["Mountain", "Mountain", "Mountain"], ["Threaten"]),
            seat([{"card": "Grizzly Bears", "tapped": True}]),
        ],
        [
            cast(0, "Threaten"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Grizzly Bears",
                        "controller": 0,
                        "tapped": False,
                        "abilities": 1,
                    }
                ]
            ),
            {"end_turn": {}},
            expect(
                battlefield=[
                    {
                        "name": "Grizzly Bears",
                        "controller": 1,
                        "tapped": False,
                        "abilities": 0,
                    }
                ]
            ),
        ],
    ),
    scenario(
        "alternative-cost-with-additional-costs",
        ["118.8", "118.9c", "118.9d", "601.2f", "702.34a"],
        "A spell is cast from the graveyard for its flashback cost of four mana. Its "
        "additional cost, a sacrifice, is still paid, and an effect that makes spells "
        "cost one more adds to the flashback cost: five mana in all, which four lands "
        "cannot pay. The spell's mana value is still the two of its mana cost, which "
        "an ability that deals damage equal to it shows. Having been cast with "
        "flashback, the spell is exiled when it leaves the stack.",
        [
            seat(
                [
                    "Plains",
                    "Plains",
                    "Swamp",
                    "Swamp",
                    "Grizzly Bears",
                    "Raging Goblin",
                ],
                ["Forest"],
                ["Rite of Oblivion"],
            ),
            seat(["Sphere of Resistance", "Kaervek the Merciless"]),
        ],
        [
            expect(cannot=[may(0, cast="Rite of Oblivion")]),
            play(0, "Forest"),
            expect(can=[may(0, cast="Rite of Oblivion")]),
            cast(
                0,
                "Rite of Oblivion",
                target("Sphere of Resistance"),
                chosen("Grizzly Bears"),
                target("player 0"),
                alternative="flashback",
            ),
            expect(
                stack=["ability of Kaervek the Merciless", "Rite of Oblivion"],
                pool=[0, 0],
                zones=[{"card": "Grizzly Bears", "zone": "graveyard"}],
                battlefield=[
                    {"name": "Plains", "count": 2, "tapped": True},
                    {"name": "Swamp", "count": 2, "tapped": True},
                    {"name": "Forest", "count": 1, "tapped": True},
                    {"name": "Raging Goblin", "count": 1},
                ],
            ),
            resolve(),
            expect(life=[18, 20], stack=["Rite of Oblivion"]),
            resolve(),
            expect(
                stack=[],
                absent=["Sphere of Resistance"],
                zones=[
                    {"card": "Sphere of Resistance", "zone": "exile"},
                    {"card": "Rite of Oblivion", "zone": "exile"},
                ],
            ),
        ],
    ),
    scenario(
        "last-in-first-out",
        ["405.5", "704.5g", "514.2"],
        "A spell cast in response resolves first. A creature dealt 3 damage survives "
        "because the spell that makes it larger, cast second, has resolved by then. "
        "The damage stays on it for the turn, so 3 more destroys it.",
        [
            seat(["Mountain", "Mountain"], ["Lightning Bolt", "Lightning Bolt"]),
            seat(["Forest", "Grizzly Bears"], ["Giant Growth"]),
        ],
        [
            cast(0, "Lightning Bolt", target("Grizzly Bears")),
            cast(1, "Giant Growth"),
            expect(stack=["Giant Growth", "Lightning Bolt"]),
            resolve(),
            expect(
                stack=["Lightning Bolt"],
                battlefield=[{"name": "Grizzly Bears", "power": 5, "toughness": 5}],
            ),
            resolve(),
            expect(
                stack=[],
                battlefield=[{"name": "Grizzly Bears", "power": 5, "toughness": 5}],
            ),
            cast(0, "Lightning Bolt", target("Grizzly Bears")),
            resolve(),
            expect(
                absent=["Grizzly Bears"],
                zones=[{"card": "Grizzly Bears", "zone": "graveyard"}],
            ),
        ],
    ),
    scenario(
        "target-gone-on-resolution",
        ["608.2b"],
        "A spell whose only target has left the battlefield by the time it resolves "
        "does nothing and is put into its owner's graveyard.",
        [
            seat(["Forest", "Grizzly Bears"], ["Giant Growth"]),
            seat(["Mountain"], ["Lightning Bolt"]),
        ],
        [
            cast(0, "Giant Growth"),
            cast(1, "Lightning Bolt", target("Grizzly Bears")),
            resolve(),
            expect(absent=["Grizzly Bears"], stack=["Giant Growth"]),
            resolve(),
            expect(
                stack=[],
                zones=[{"card": "Giant Growth", "zone": "graveyard"}],
                life=[20, 20],
            ),
        ],
    ),
]
