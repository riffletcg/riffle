"""The cards and scenarios for every card type and zone.

They cover permanents, tokens, copies, and commanders.
"""

from helpers import (
    ANY_TARGET,
    CREATURE,
    YOUR_CREATURES,
    activate,
    attack,
    begin,
    block,
    cast,
    chapter,
    chosen,
    creature,
    end_combat,
    expect,
    held,
    kw,
    may,
    nth,
    resolve,
    scenario,
    seat,
    spell,
    static,
    tap_for,
    target,
    turn,
)

PLANESWALKER = {"objects": {"types": ["planeswalker"]}}


def loyalty(change, effects, *targets):
    """Write a loyalty ability: its cost in loyalty counters, and what it does."""
    ability = {"kind": "activated", "cost": {"loyalty": change}, "effects": effects}
    if targets:
        ability["targets"] = list(targets)
    return ability


def planeswalker(name, starting, *abilities):
    """Write a planeswalker with three mana in its cost."""
    return dict(
        name=name,
        type="Legendary Planeswalker — Tester",
        cost="{2}{W}",
        supertypes=["legendary"],
        types=["planeswalker"],
        subtypes=["tester"],
        loyalty=starting,
        abilities=list(abilities),
    )


PLANESWALKERS = [
    planeswalker(
        "Loyal Planeswalker",
        3,
        loyalty(1, [{"gain_life": {"amount": 2}}]),
        loyalty(-2, [{"damage": {"amount": 2, "to": {"target": 0}}}], ANY_TARGET),
    ),
    planeswalker(
        "Second Planeswalker",
        2,
        loyalty(1, [{"lose_life": {"who": "opponents", "amount": 1}}]),
    ),
    planeswalker(
        "Last Stand Planeswalker",
        3,
        loyalty(-4, [{"lose_life": {"who": "opponents", "amount": 4}}]),
    ),
    dict(
        name="Loyal Gift",
        type="Instant",
        cost="{G}",
        types=["instant"],
        abilities=[
            spell(
                [PLANESWALKER],
                [{"put_counters": {"what": {"target": 0}, "counter": "loyalty"}}],
            )
        ],
    ),
    dict(
        name="Loyalty Scales",
        type="Artifact",
        cost="{G}",
        types=["artifact"],
        abilities=[
            static(
                {
                    "replacement": {
                        "event": {
                            "counters": {
                                "on": {"each": {"controller": "you"}},
                                "counter": "loyalty",
                            }
                        },
                        "with": {"plus": 1},
                    }
                }
            )
        ],
    ),
]

BATTLES = [
    dict(
        name="Plain Battle", type="Battle", cost="{1}{R}", types=["battle"], defense=3
    ),
]


def attached(card, host):
    """Place a permanent on the battlefield attached to another."""
    return {"card": card, "attached_to": host}


SAGAS = [
    dict(
        name="Three Chapter Saga",
        type="Enchantment — Saga",
        cost="{1}{G}",
        types=["enchantment"],
        subtypes=["saga"],
        abilities=[
            chapter(1, {"gain_life": {"amount": 1}}),
            chapter(2, {"lose_life": {"who": "opponents", "amount": 2}}),
            chapter(3, {"gain_life": {"amount": 4}}),
        ],
    ),
    dict(
        name="Lore Lesson",
        type="Instant",
        cost="{U}",
        types=["instant"],
        abilities=[
            spell(
                [{"objects": {"subtypes": ["saga"]}}],
                [
                    {
                        "put_counters": {
                            "what": {"target": 0},
                            "counter": "lore",
                            "count": 2,
                        }
                    }
                ],
            )
        ],
    ),
]

AURAS = [
    creature("Permanent Ogre", "{2}{R}", 3, 3),
    dict(
        name="Featherweight Charm",
        type="Enchantment — Aura",
        cost="{W}",
        types=["enchantment"],
        subtypes=["aura"],
        abilities=[
            {
                "kind": "enchant",
                "target": {"objects": {"types": ["creature"], "power": {"at_most": 2}}},
            },
            static(
                {
                    "continuous": {
                        "affects": "attached",
                        "modify": [{"gain": [kw("flying")]}],
                    }
                }
            ),
        ],
    ),
    dict(
        name="Veiled Tester",
        type="Creature — Tester",
        cost="{U}",
        types=["creature"],
        subtypes=["tester"],
        power=1,
        toughness=1,
        abilities=[kw("shroud")],
    ),
    dict(
        name="Aura Recall",
        type="Sorcery",
        cost="{1}{W}",
        types=["sorcery"],
        abilities=[
            spell(
                [{"objects": {"zone": "exile", "subtypes": ["aura"], "owner": "you"}}],
                [{"return": {"what": {"target": 0}, "to": "battlefield"}}],
            )
        ],
    ),
]

EQUIPMENT = [
    dict(
        name="Tester's Sword",
        type="Artifact — Equipment",
        cost="{1}",
        types=["artifact"],
        subtypes=["equipment"],
        abilities=[
            static(
                {
                    "continuous": {
                        "affects": "attached",
                        "modify": [{"add_power_toughness": [2, 1]}],
                    }
                }
            ),
            {"kind": "keyword", "keyword": "equip", "cost": {"mana": "{1}"}},
        ],
    ),
    dict(
        name="Tester's Rampart",
        type="Artifact — Fortification",
        cost="{1}",
        types=["artifact"],
        subtypes=["fortification"],
        abilities=[
            static(
                {
                    "continuous": {
                        "affects": "attached",
                        "modify": [{"gain": [kw("indestructible")]}],
                    }
                }
            ),
            {"kind": "keyword", "keyword": "fortify", "cost": {"mana": "{1}"}},
        ],
    ),
    dict(
        name="Animate Tool",
        type="Instant",
        cost="{U}",
        types=["instant"],
        abilities=[
            spell(
                [{"objects": {"types": ["artifact"]}}],
                [
                    {
                        "continuous": {
                            "affects": {"target": 0},
                            "modify": [
                                {"add_types": ["creature"]},
                                {"set_power_toughness": [2, 2]},
                            ],
                        }
                    }
                ],
            )
        ],
    ),
]


def level(lowest, highest, modify):
    """Write a leveler's static ability for a range of levels."""
    counted = {"of": "this", "counter": "level", "at_least": lowest}
    if highest:
        counted["at_most"] = highest
    return static(
        {"continuous": {"affects": "this", "modify": modify}},
        condition={"counters": counted},
    )


def transforms(cost):
    """Write the ability "Cost: transform this permanent"."""
    return {
        "kind": "activated",
        "cost": {"mana": cost},
        "effects": [{"transform": {"what": "this"}}],
    }


DOUBLE_FACED = [
    dict(
        name="Daybreak Tester",
        type="Creature — Tester",
        cost="{1}{G}",
        types=["creature"],
        subtypes=["tester"],
        power=1,
        toughness=1,
        abilities=[transforms("{2}")],
        back=dict(
            name="Nightfall Tester",
            colours=["green"],
            types=["creature"],
            subtypes=["tester"],
            power=3,
            toughness=3,
            abilities=[transforms("{2}")],
        ),
    ),
    dict(
        name="Measuring Gift",
        type="Instant",
        cost="{G}",
        types=["instant"],
        abilities=[
            spell(
                [CREATURE], [{"gain_life": {"amount": {"mana_value": {"target": 0}}}}]
            )
        ],
    ),
    dict(
        name="Small Remembrance",
        type="Sorcery",
        cost="{B}",
        types=["sorcery"],
        abilities=[
            spell(
                [
                    {
                        "objects": {
                            "zone": "graveyard",
                            "types": ["creature"],
                            "power": {"at_most": 1},
                        }
                    }
                ],
                [{"return": {"what": {"target": 0}, "to": "hand"}}],
            )
        ],
    ),
]

TOKENS = [
    dict(
        name="Mourning Tester",
        type="Creature — Tester",
        cost="{1}{B}",
        types=["creature"],
        subtypes=["tester"],
        power=0,
        toughness=3,
        abilities=[
            {
                "kind": "triggered",
                "when": {
                    "moves": {
                        "what": {"each": {"types": ["creature"]}},
                        "from": "battlefield",
                        "to": "graveyard",
                    }
                },
                "effects": [{"gain_life": {"amount": 1}}],
            }
        ],
    ),
    dict(
        name="Mirror Tester",
        type="Sorcery",
        cost="{1}{U}",
        types=["sorcery"],
        abilities=[spell([CREATURE], [{"copy_tokens": {"of": {"target": 0}}}])],
    ),
    dict(
        name="Recall Tester",
        type="Instant",
        cost="{U}",
        types=["instant"],
        abilities=[
            spell([CREATURE], [{"return": {"what": {"target": 0}, "to": "hand"}}])
        ],
    ),
    dict(
        name="Twin Tester",
        type="Instant",
        cost="{U}",
        types=["instant"],
        abilities=[
            spell(
                [{"objects": {"zone": "stack", "types": ["instant", "sorcery"]}}],
                [{"copy_spell": {"what": {"target": 0}}}],
            )
        ],
    ),
]


def commander(name, cost, power, toughness, *abilities):
    """Write a legendary creature to be a commander."""
    return dict(
        name=name,
        type="Legendary Creature — Tester",
        cost=cost,
        supertypes=["legendary"],
        types=["creature"],
        subtypes=["tester"],
        power=power,
        toughness=toughness,
        abilities=list(abilities),
    )


COMMANDERS = [
    commander("Tester Commander", "{1}{G}", 2, 2),
    commander("Second Commander", "{W}", 1, 1),
    commander("Towering Commander", "{G}", 8, 8, kw("vigilance"), kw("haste")),
    dict(
        name="Towering Tester",
        type="Creature — Tester",
        cost="{6}{G}{G}",
        types=["creature"],
        subtypes=["tester"],
        power=8,
        toughness=8,
        abilities=[kw("vigilance")],
    ),
]

OTHER_FACES = [
    dict(
        name="Valley Lesson",
        type="Sorcery // Land",
        cost="{1}{U}",
        types=["sorcery"],
        abilities=[spell([], [{"draw": {"count": 2}}])],
        back=dict(name="Valley Pool", types=["land"], abilities=[tap_for("{U}")]),
        back_kind="modal",
    ),
    dict(
        name="Brook Charm",
        type="Instant // Creature — Giant",
        cost="{G}",
        types=["instant"],
        abilities=[spell([], [{"gain_life": {"amount": 3}}])],
        back=dict(
            name="Brook Giant",
            cost="{4}{G}",
            types=["creature"],
            subtypes=["giant"],
            power=5,
            toughness=5,
        ),
        back_kind="modal",
    ),
    dict(
        name="Apprentice Tester",
        type="Creature — Tester",
        cost="{1}{W}",
        types=["creature"],
        subtypes=["tester"],
        power=1,
        toughness=1,
        abilities=[
            {
                "kind": "activated",
                "cost": {"tap": True},
                "effects": [{"flip_card": {"what": "this"}}],
            }
        ],
        back=dict(
            name="Master Tester",
            cost="{1}{W}",
            types=["creature"],
            subtypes=["tester"],
            power=3,
            toughness=3,
        ),
        back_kind="flips",
    ),
    dict(
        name="Moonlit Turn",
        type="Instant",
        cost="{U}",
        types=["instant"],
        abilities=[spell([CREATURE], [{"transform": {"what": {"target": 0}}}])],
    ),
    dict(
        name="Questing Tester",
        type="Creature — Tester",
        cost="{2}{G}",
        types=["creature"],
        subtypes=["tester"],
        power=3,
        toughness=3,
        back=dict(
            name="Tester's Errand",
            cost="{G}",
            types=["sorcery"],
            subtypes=["adventure"],
            abilities=[spell([], [{"gain_life": {"amount": 2}}])],
        ),
        back_kind="adventure",
    ),
    dict(
        name="Fire Tester",
        type="Instant // Instant",
        cost="{1}{R}",
        types=["instant"],
        abilities=[
            spell([ANY_TARGET], [{"damage": {"amount": 2, "to": {"target": 0}}}])
        ],
        back=dict(
            name="Ice Tester",
            cost="{1}{U}",
            types=["instant"],
            abilities=[spell([], [{"draw": {}}])],
        ),
        back_kind="split",
    ),
    dict(
        name="Heavy Memory",
        type="Sorcery",
        cost="{B}",
        types=["sorcery"],
        abilities=[
            spell(
                [
                    {
                        "objects": {
                            "zone": "graveyard",
                            "owner": "you",
                            "mana_value": {"at_least": 4},
                        }
                    }
                ],
                [{"return": {"what": {"target": 0}, "to": "hand"}}],
            )
        ],
    ),
    dict(
        name="Leveling Tester",
        type="Creature — Tester",
        cost="{W}",
        types=["creature"],
        subtypes=["tester"],
        power=1,
        toughness=1,
        abilities=[
            {"kind": "keyword", "keyword": "level up", "cost": {"mana": "{1}"}},
            level(1, 2, [{"set_power_toughness": [2, 2]}]),
            level(3, None, [{"set_power_toughness": [4, 4]}, {"gain": [kw("flying")]}]),
        ],
    ),
]


def class_level(level, cost):
    """Write a Class's class level ability: "Cost: Level N"."""
    return {
        "kind": "keyword",
        "keyword": "class level",
        "amount": level,
        "cost": {"mana": cost},
    }


def from_level(level, modify):
    """Write a Class's static ability that its creatures have from a level on."""
    return static(
        {"continuous": {"affects": YOUR_CREATURES, "modify": modify}},
        condition={"is": {"amount": {"level": "this"}, "at_least": level}},
    )


MELDED = dict(
    name="Twinned Colossus",
    colours=["white"],
    types=["creature"],
    subtypes=["tester"],
    power=9,
    toughness=9,
    abilities=[kw("trample")],
)

OTHER_KINDS = [
    dict(
        name="Training Class",
        type="Enchantment — Class",
        cost="{W}",
        types=["enchantment"],
        subtypes=["class"],
        abilities=[
            static(
                {
                    "continuous": {
                        "affects": YOUR_CREATURES,
                        "modify": [{"add_power_toughness": [1, 0]}],
                    }
                }
            ),
            class_level(2, "{1}{W}"),
            {
                "kind": "triggered",
                "when": {"levels": {"what": "this", "level": 2}},
                "effects": [{"gain_life": {"amount": 3}}],
            },
            from_level(2, [{"gain": [kw("vigilance")]}]),
            class_level(3, "{2}{W}"),
            from_level(3, [{"add_power_toughness": [1, 1]}]),
        ],
    ),
    dict(
        name="Meld Tester",
        type="Creature — Tester",
        cost="{1}{W}",
        types=["creature"],
        subtypes=["tester"],
        power=2,
        toughness=2,
        abilities=[
            {
                "kind": "activated",
                "cost": {"mana": "{2}"},
                "effects": [{"meld": {"with": "Pair Tester"}}],
            }
        ],
        back=MELDED,
        back_kind="melds",
    ),
    dict(
        name="Pair Tester",
        type="Creature — Tester",
        cost="{2}{W}",
        types=["creature"],
        subtypes=["tester"],
        power=3,
        toughness=3,
        back=MELDED,
        back_kind="melds",
    ),
    dict(
        name="Measured Ruin",
        type="Instant",
        cost="{B}",
        types=["instant"],
        abilities=[
            spell(
                [CREATURE],
                [
                    {
                        "lose_life": {
                            "who": "you",
                            "amount": {"mana_value": {"target": 0}},
                        }
                    },
                    {"destroy": {"what": {"target": 0}}},
                ],
            )
        ],
    ),
    dict(
        name="Tester Siege",
        type="Battle — Siege",
        cost="{2}{R}",
        types=["battle"],
        subtypes=["siege"],
        defense=3,
        back=dict(
            name="Siege Victor",
            colours=["red"],
            types=["creature"],
            subtypes=["tester"],
            power=4,
            toughness=4,
        ),
    ),
    dict(
        name="Dawn Tester",
        type="Creature — Werewolf",
        cost="{1}{G}",
        types=["creature"],
        subtypes=["werewolf"],
        power=2,
        toughness=2,
        abilities=[kw("daybound")],
        back=dict(
            name="Dusk Tester",
            colours=["green"],
            types=["creature"],
            subtypes=["werewolf"],
            power=4,
            toughness=4,
            abilities=[kw("nightbound")],
        ),
    ),
]

CARDS = (
    PLANESWALKERS
    + BATTLES
    + SAGAS
    + AURAS
    + EQUIPMENT
    + DOUBLE_FACED
    + TOKENS
    + COMMANDERS
    + OTHER_FACES
    + OTHER_KINDS
)

PLANESWALKER_SCENARIOS = [
    scenario(
        "planeswalker-enters-with-loyalty",
        ["209", "306.5b", "606.4"],
        "A planeswalker enters with as many loyalty counters as its printed loyalty. "
        "The cost of a loyalty ability is paid as the ability is activated: the "
        "counters are gone before the ability resolves. It may be activated the turn "
        "the planeswalker enters.",
        [seat(["Plains", "Plains", "Plains"], ["Loyal Planeswalker"]), seat()],
        [
            cast(0, "Loyal Planeswalker"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Loyal Planeswalker",
                        "types": ["planeswalker"],
                        "counters": {"loyalty": 3},
                    }
                ]
            ),
            nth(activate(0, "Loyal Planeswalker", target("player 1")), 1),
            expect(
                battlefield=[
                    {"name": "Loyal Planeswalker", "counters": {"loyalty": 1}}
                ],
                stack=["ability of Loyal Planeswalker"],
                life=[20, 20],
            ),
            resolve(),
            expect(life=[20, 18], stack=[]),
        ],
    ),
    scenario(
        "printed-loyalty-is-put-on-as-it-enters",
        ["122.6", "306.5b", "614.1c"],
        "The loyalty counters a planeswalker enters with for its printed loyalty are "
        "put on it as it enters, so an effect that puts one more loyalty counter "
        "wherever loyalty counters are put gives it one more.",
        [
            seat(
                ["Plains", "Plains", "Plains", "Loyalty Scales"], ["Loyal Planeswalker"]
            ),
            seat(),
        ],
        [
            cast(0, "Loyal Planeswalker"),
            resolve(),
            expect(
                battlefield=[{"name": "Loyal Planeswalker", "counters": {"loyalty": 4}}]
            ),
        ],
    ),
    scenario(
        "loyalty-ability-timing",
        ["606.3", "606.4"],
        "A loyalty ability is activated only by the planeswalker's controller, in a "
        "main phase of that player's turn, with the stack empty, and only if no "
        "loyalty ability of that permanent has been activated this turn. A second "
        "planeswalker's ability is its own: it may be activated once the stack is "
        "empty again.",
        [
            seat(["Loyal Planeswalker", "Second Planeswalker"]),
            seat(["Last Stand Planeswalker"]),
        ],
        [
            expect(
                can=[
                    may(0, activate="Loyal Planeswalker"),
                    may(0, activate="Second Planeswalker"),
                ]
            ),
            activate(0, "Loyal Planeswalker"),
            expect(
                battlefield=[
                    {"name": "Loyal Planeswalker", "counters": {"loyalty": 4}}
                ],
                stack=["ability of Loyal Planeswalker"],
                life=[20, 20],
                cannot=[
                    may(0, activate="Loyal Planeswalker"),
                    may(0, activate="Second Planeswalker"),
                ],
            ),
            resolve(),
            expect(
                life=[22, 20],
                cannot=[may(0, activate="Loyal Planeswalker")],
                can=[may(0, activate="Second Planeswalker")],
            ),
            activate(0, "Second Planeswalker"),
            resolve(),
            expect(
                life=[22, 19],
                battlefield=[
                    {"name": "Second Planeswalker", "counters": {"loyalty": 3}}
                ],
                cannot=[may(0, activate="Second Planeswalker")],
            ),
        ],
    ),
    scenario(
        "loyalty-ability-not-in-combat",
        ["606.3"],
        "A loyalty ability may not be activated outside a main phase, though the stack "
        "is empty and it is the controller's turn.",
        [seat(["Loyal Planeswalker"]), seat()],
        [
            expect(can=[may(0, activate="Loyal Planeswalker")]),
            begin("beginning_of_combat"),
            expect(cannot=[may(0, activate="Loyal Planeswalker")]),
            begin("postcombat_main"),
            expect(can=[may(0, activate="Loyal Planeswalker")]),
        ],
    ),
    scenario(
        "loyalty-cost-must-be-payable",
        ["606", "704.5i", "113.7a"],
        "An ability that costs four loyalty may not be activated with three counters. "
        "With a fourth it may, though on another player's turn it still may not. "
        "Paying leaves the planeswalker with no loyalty, so it is put into its owner's "
        "graveyard while its ability is on the stack, and the ability resolves all the "
        "same.",
        [
            seat(["Last Stand Planeswalker", "Forest"], ["Loyal Gift"]),
            seat(["Second Planeswalker"]),
        ],
        [
            expect(
                cannot=[
                    may(0, activate="Last Stand Planeswalker"),
                    may(1, activate="Second Planeswalker"),
                ]
            ),
            cast(0, "Loyal Gift", target("Last Stand Planeswalker")),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Last Stand Planeswalker", "counters": {"loyalty": 4}}
                ],
                can=[may(0, activate="Last Stand Planeswalker")],
            ),
            activate(0, "Last Stand Planeswalker"),
            expect(
                stack=["ability of Last Stand Planeswalker"],
                absent=["Last Stand Planeswalker"],
                zones=[{"card": "Last Stand Planeswalker", "zone": "graveyard"}],
                life=[20, 20],
            ),
            resolve(),
            expect(life=[20, 16], stack=[]),
        ],
    ),
    scenario(
        "damage-to-planeswalker",
        ["120.3c", "306", "704.5i"],
        "Damage dealt to a planeswalker removes that many loyalty counters from it and "
        "is not marked on it. One with no loyalty counters is put into its owner's "
        "graveyard.",
        [
            seat(["Loyal Planeswalker"]),
            seat(["Prodigal Pyromancer", "Mountain"], ["Lightning Bolt"]),
        ],
        [
            activate(1, "Prodigal Pyromancer", target("Loyal Planeswalker")),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Loyal Planeswalker",
                        "counters": {"loyalty": 2},
                        "damage": 0,
                    }
                ]
            ),
            cast(1, "Lightning Bolt", target("Loyal Planeswalker")),
            resolve(),
            expect(
                absent=["Loyal Planeswalker"],
                zones=[{"card": "Loyal Planeswalker", "zone": "graveyard"}],
                life=[20, 20],
            ),
        ],
        active=1,
    ),
    scenario(
        "planeswalker-attacked",
        ["306", "508.1", "509.1", "510.1", "120.3c"],
        "Creatures attack a planeswalker. Its controller is the defending player and "
        "may block them. The attacker that is not blocked deals its combat damage to "
        "the planeswalker, which loses that many loyalty counters; the player is dealt "
        "none.",
        [
            seat(["Loyal Planeswalker", "Llanowar Elves"]),
            seat(["Grizzly Bears", "Raging Goblin"]),
        ],
        [
            begin(
                "declare_attackers",
                attack("Grizzly Bears", "Loyal Planeswalker"),
                attack("Raging Goblin", "Loyal Planeswalker"),
            ),
            begin("declare_blockers", block("Llanowar Elves", "Raging Goblin")),
            begin("combat_damage"),
            expect(
                life=[20, 20],
                battlefield=[
                    {"name": "Loyal Planeswalker", "counters": {"loyalty": 1}}
                ],
                absent=["Llanowar Elves", "Raging Goblin"],
            ),
        ],
        active=1,
    ),
]

BATTLE_SCENARIOS = [
    scenario(
        "battle-enters-with-defense",
        ["210", "310", "120.3", "704.5v"],
        "A battle enters with as many defense counters as its printed defense. Damage "
        "dealt to it removes that many, and a battle with none is put into its owner's "
        "graveyard.",
        [
            seat(
                ["Mountain", "Mountain", "Mountain", "Mountain"],
                ["Plain Battle", "Lightning Bolt"],
            ),
            seat(["Prodigal Pyromancer"]),
        ],
        [
            cast(0, "Plain Battle"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Plain Battle",
                        "types": ["battle"],
                        "counters": {"defense": 3},
                    }
                ]
            ),
            activate(1, "Prodigal Pyromancer", target("Plain Battle")),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Plain Battle", "counters": {"defense": 2}, "damage": 0}
                ]
            ),
            cast(0, "Lightning Bolt", target("Plain Battle")),
            resolve(),
            expect(
                absent=["Plain Battle"],
                zones=[{"card": "Plain Battle", "zone": "graveyard"}],
            ),
        ],
    ),
    scenario(
        "battle-attacked",
        ["310", "508.1", "509.1", "510.1", "120.3"],
        "A battle's protector is an opponent of its controller, so the controller's "
        "creatures may attack it, and the protector is the defending player who may "
        "block them. The attacker that is not blocked removes defense counters from "
        "the battle, and no player is dealt damage.",
        [
            seat(["Plain Battle", "Grizzly Bears", "Raging Goblin"]),
            seat(["Llanowar Elves"]),
        ],
        [
            begin(
                "declare_attackers",
                attack("Grizzly Bears", "Plain Battle"),
                attack("Raging Goblin", "Plain Battle"),
            ),
            expect(
                battlefield=[
                    {"name": "Grizzly Bears", "attacking": True, "tapped": True}
                ]
            ),
            begin("declare_blockers", block("Llanowar Elves", "Raging Goblin")),
            begin("combat_damage"),
            expect(
                life=[20, 20],
                battlefield=[{"name": "Plain Battle", "counters": {"defense": 1}}],
                absent=["Llanowar Elves", "Raging Goblin"],
            ),
        ],
    ),
]

SAGA = "Three Chapter Saga"

SAGA_SCENARIOS = [
    scenario(
        "saga-chapters",
        ["715.2", "715.3", "715.4", "704.5s"],
        "A Saga enters with a lore counter, which triggers its first chapter, and gets "
        "another as each precombat main phase of its controller begins. Each chapter "
        "triggers once, as the counters reach its number. With as many counters as it "
        "has chapters, the Saga is sacrificed, but only once the last chapter's "
        "ability has left the stack.",
        [seat(["Forest", "Forest"], [SAGA]), seat()],
        [
            cast(0, SAGA),
            resolve(),
            expect(
                battlefield=[{"name": SAGA, "counters": {"lore": 1}}],
                stack=["ability of " + SAGA],
            ),
            resolve(),
            expect(life=[21, 20], stack=[]),
            begin("precombat_main"),
            expect(
                battlefield=[{"name": SAGA, "counters": {"lore": 2}}],
                stack=["ability of " + SAGA],
            ),
            resolve(),
            expect(life=[21, 18], stack=[]),
            begin("precombat_main"),
            expect(
                battlefield=[{"name": SAGA, "counters": {"lore": 3}}],
                stack=["ability of " + SAGA],
            ),
            resolve(),
            expect(
                life=[25, 18],
                stack=[],
                absent=[SAGA],
                zones=[{"card": SAGA, "zone": "graveyard"}],
            ),
        ],
    ),
    scenario(
        "saga-lore-counter-on-its-controllers-turn",
        ["715.3"],
        "A Saga gets no lore counter as another player's precombat main phase begins.",
        [seat([SAGA]), seat()],
        [
            begin("precombat_main"),
            expect(
                battlefield=[{"name": SAGA, "counters": {"lore": 1}}],
                stack=[],
                life=[20, 20],
            ),
        ],
        active=1,
    ),
    scenario(
        "saga-two-chapters-at-once",
        ["715.2", "715.4", "704.5s"],
        "Two lore counters put at once on a Saga with one take it past its second "
        "chapter to its third, so both trigger, and the first does not trigger again. "
        "The Saga has as many counters as chapters from then on, and stays until both "
        "abilities have left the stack.",
        [seat([SAGA, "Island"], ["Lore Lesson"]), seat()],
        [
            cast(0, "Lore Lesson"),
            resolve(),
            expect(
                battlefield=[{"name": SAGA, "counters": {"lore": 3}}],
                stack=["ability of " + SAGA, "ability of " + SAGA],
                life=[20, 20],
            ),
            resolve(),
            expect(
                battlefield=[{"name": SAGA, "counters": {"lore": 3}}],
                stack=["ability of " + SAGA],
                life=[24, 20],
            ),
            resolve(),
            expect(
                life=[24, 18],
                stack=[],
                absent=[SAGA],
                zones=[{"card": SAGA, "zone": "graveyard"}],
            ),
        ],
    ),
]

CHARM = "Featherweight Charm"
SWORD = "Tester's Sword"

AURA_SCENARIOS = [
    scenario(
        "enchant-restricts-the-target",
        ["303.4a", "702.5a", "601.2c"],
        "An Aura spell targets what its enchant ability names. With no creature of "
        "power 2 or less to target, the Aura may not be cast; once there is one, it "
        "may.",
        [
            seat(["Plains", "Forest", "Forest"], [CHARM, "Grizzly Bears"]),
            seat(["Permanent Ogre"]),
        ],
        [
            expect(cannot=[may(0, cast=CHARM)]),
            cast(0, "Grizzly Bears", {"tap": "Forest"}, {"tap": "Forest"}),
            resolve(),
            expect(can=[may(0, cast=CHARM)]),
            cast(0, CHARM),
            resolve(),
            expect(
                battlefield=[
                    {"name": CHARM, "attached_to": "Grizzly Bears"},
                    {"name": "Grizzly Bears", "keywords": ["flying"]},
                    {"name": "Permanent Ogre", "not_keywords": ["flying"]},
                ]
            ),
        ],
    ),
    scenario(
        "aura-spell-with-illegal-target",
        ["608.2b", "303.4a", "702.5a"],
        "The creature an Aura spell targets grows past what the Aura may enchant "
        "before the spell resolves. The creature is still there, but it is no longer a "
        "legal target, so the spell does not resolve and is put into its owner's "
        "graveyard.",
        [
            seat(["Plains"], [CHARM]),
            seat(["Grizzly Bears", "Forest"], ["Giant Growth"]),
        ],
        [
            cast(0, CHARM),
            cast(1, "Giant Growth"),
            resolve(),
            expect(battlefield=[{"name": "Grizzly Bears", "power": 5}], stack=[CHARM]),
            resolve(),
            expect(
                stack=[],
                absent=[CHARM],
                zones=[{"card": CHARM, "zone": "graveyard"}],
                battlefield=[{"name": "Grizzly Bears", "not_keywords": ["flying"]}],
            ),
        ],
    ),
    scenario(
        "aura-on-what-it-may-no-longer-enchant",
        ["303.4c", "303.4e", "704.5m"],
        "An Aura's controller and the enchanted creature's controller are different "
        "players. When the creature grows past what the Aura may enchant, the Aura is "
        "put into its owner's graveyard, and the creature loses what the Aura gave it.",
        [
            seat(["Plains"], [CHARM]),
            seat(["Grizzly Bears", "Forest"], ["Giant Growth"]),
        ],
        [
            cast(0, CHARM),
            resolve(),
            expect(
                battlefield=[
                    {"name": CHARM, "controller": 0, "attached_to": "Grizzly Bears"},
                    {"name": "Grizzly Bears", "controller": 1, "keywords": ["flying"]},
                ]
            ),
            cast(1, "Giant Growth"),
            resolve(),
            expect(
                absent=[CHARM],
                zones=[{"card": CHARM, "zone": "graveyard"}],
                hand=[0, 0],
                battlefield=[
                    {"name": "Grizzly Bears", "power": 5, "not_keywords": ["flying"]}
                ],
            ),
        ],
    ),
    scenario(
        "aura-when-its-permanent-leaves",
        ["303.4c", "704.5m"],
        "When the enchanted creature leaves the battlefield, the Aura is put into its "
        "owner's graveyard.",
        [
            seat([attached(CHARM, "Grizzly Bears")]),
            seat(["Grizzly Bears", "Mountain"], ["Lightning Bolt"]),
        ],
        [
            cast(1, "Lightning Bolt", target("Grizzly Bears")),
            resolve(),
            expect(
                absent=[CHARM, "Grizzly Bears"],
                zones=[
                    {"card": CHARM, "zone": "graveyard"},
                    {"card": "Grizzly Bears", "zone": "graveyard"},
                ],
            ),
        ],
        active=1,
    ),
    scenario(
        "aura-enters-without-being-cast",
        ["303.4f", "702.11b", "115.1"],
        "An Aura put onto the battlefield by an effect targets nothing: its controller "
        "chooses what it enchants as it enters. So it may be put on an opponent's "
        "creature with hexproof or shroud, neither of which the same Aura could target "
        "as a spell.",
        [
            seat(["Plains", "Plains", "Plains"], [CHARM, "Aura Recall"], exile=[CHARM]),
            seat(["Dungrove Elder", "Veiled Tester", "Forest", "Forest"]),
        ],
        [
            expect(
                battlefield=[
                    {"name": "Dungrove Elder", "power": 2, "keywords": ["hexproof"]}
                ],
                cannot=[may(0, cast=CHARM)],
            ),
            cast(0, "Aura Recall"),
            resolve(chosen("Dungrove Elder")),
            expect(
                battlefield=[
                    {"name": CHARM, "controller": 0, "attached_to": "Dungrove Elder"},
                    {"name": "Dungrove Elder", "controller": 1, "keywords": ["flying"]},
                ]
            ),
        ],
    ),
    scenario(
        "aura-with-nothing-to-enchant-stays",
        ["303.4g"],
        "An Aura that an effect would put onto the battlefield, with nothing there "
        "that it could enchant, stays in the zone it is in: here exile, not the "
        "graveyard it would be put into had it entered enchanting nothing.",
        [
            seat(["Plains", "Plains"], ["Aura Recall"], exile=[CHARM]),
            seat(["Permanent Ogre"]),
        ],
        [
            cast(0, "Aura Recall"),
            resolve(),
            expect(absent=[CHARM], zones=[{"card": CHARM, "zone": "exile"}], stack=[]),
        ],
    ),
]

EQUIPMENT_SCENARIOS = [
    scenario(
        "equip-moves-the-equipment",
        ["301.5", "702.6a", "701.3a"],
        "Equip attaches the Equipment to a creature its controller controls, at the "
        "time a sorcery could be cast. What the Equipment gives follows it: when it is "
        "moved to a second creature, the first no longer has the bonus.",
        [
            seat(
                [SWORD, "Grizzly Bears", "Raging Goblin", "Forest", "Forest", "Forest"]
            ),
            seat(),
        ],
        [
            activate(0, SWORD, target("Grizzly Bears")),
            expect(stack=["ability of " + SWORD], cannot=[may(0, activate=SWORD)]),
            resolve(),
            expect(
                battlefield=[
                    {"name": SWORD, "attached_to": "Grizzly Bears"},
                    {"name": "Grizzly Bears", "power": 4, "toughness": 3},
                    {"name": "Raging Goblin", "power": 1, "toughness": 1},
                ]
            ),
            activate(0, SWORD, target("Raging Goblin")),
            resolve(),
            expect(
                battlefield=[
                    {"name": SWORD, "attached_to": "Raging Goblin"},
                    {"name": "Grizzly Bears", "power": 2, "toughness": 2},
                    {"name": "Raging Goblin", "power": 3, "toughness": 2},
                ],
                can=[may(0, activate=SWORD)],
            ),
            begin("beginning_of_combat"),
            expect(cannot=[may(0, activate=SWORD)]),
        ],
    ),
    scenario(
        "equip-only-your-own-creature",
        ["702.6a"],
        "Equip targets a creature the Equipment's controller controls. With only an "
        "opponent's creature on the battlefield, it may not be activated.",
        [seat([SWORD, "Forest"]), seat(["Grizzly Bears"])],
        [expect(cannot=[may(0, activate=SWORD)])],
    ),
    scenario(
        "equipment-stays-when-its-creature-leaves",
        ["301.5", "704.5n"],
        "When the equipped creature is destroyed, the Equipment stays on the "
        "battlefield, attached to nothing and under the same player's control.",
        [
            seat([attached(SWORD, "Grizzly Bears"), "Grizzly Bears"]),
            seat(["Mountain"], ["Lightning Bolt"]),
        ],
        [
            expect(battlefield=[{"name": "Grizzly Bears", "power": 4, "toughness": 3}]),
            cast(1, "Lightning Bolt", target("Grizzly Bears")),
            resolve(),
            expect(
                absent=["Grizzly Bears"],
                battlefield=[{"name": SWORD, "controller": 0, "attached_to": ""}],
            ),
        ],
        active=1,
    ),
    scenario(
        "equipment-that-becomes-a-creature-comes-off",
        ["301.5c", "704.5n"],
        "An Equipment that becomes a creature may not be attached to anything: it "
        "comes off the creature it was on and stays on the battlefield. When it stops "
        "being a creature it is still attached to nothing.",
        [
            seat(
                [attached(SWORD, "Grizzly Bears"), "Grizzly Bears", "Island"],
                ["Animate Tool"],
            ),
            seat(),
        ],
        [
            cast(0, "Animate Tool"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": SWORD,
                        "types": ["artifact", "creature"],
                        "power": 2,
                        "toughness": 2,
                        "attached_to": "",
                    },
                    {"name": "Grizzly Bears", "power": 2, "toughness": 2},
                ]
            ),
            {"end_turn": {}},
            expect(
                battlefield=[
                    {"name": SWORD, "types": ["artifact"], "attached_to": ""},
                    {"name": "Grizzly Bears", "power": 2, "toughness": 2},
                ]
            ),
        ],
    ),
    scenario(
        "equipment-on-what-stops-being-a-creature",
        ["301.5", "704.5n"],
        "An Equipment is attached to an artifact that is a creature only until the end "
        "of the turn. When the artifact stops being a creature, the Equipment comes "
        "off it.",
        [seat([SWORD, "Lotus Petal", "Island", "Forest"], ["Animate Tool"]), seat()],
        [
            cast(0, "Animate Tool", target("Lotus Petal"), {"tap": "Island"}),
            resolve(),
            activate(0, SWORD, {"tap": "Forest"}),
            resolve(),
            expect(
                battlefield=[
                    {"name": SWORD, "attached_to": "Lotus Petal"},
                    {"name": "Lotus Petal", "power": 4, "toughness": 3},
                ]
            ),
            {"end_turn": {}},
            expect(
                battlefield=[
                    {"name": SWORD, "attached_to": ""},
                    {"name": "Lotus Petal", "types": ["artifact"]},
                ]
            ),
        ],
    ),
    scenario(
        "fortify-a-land",
        ["301.6", "702.67a"],
        "Fortify attaches a Fortification to a land its controller controls, as equip "
        "does an Equipment to a creature. It may not be put on a creature.",
        [seat(["Tester's Rampart", "Forest", "Grizzly Bears"]), seat()],
        [
            activate(0, "Tester's Rampart"),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Tester's Rampart", "attached_to": "Forest"},
                    {"name": "Forest", "keywords": ["indestructible"]},
                    {"name": "Grizzly Bears", "not_keywords": ["indestructible"]},
                ]
            ),
        ],
    ),
]

DAY = "Daybreak Tester"
NIGHT = "Nightfall Tester"


def tapping(*lands):
    """Answer that each named land is tapped for mana, in order."""
    return [{"tap": land} for land in lands]


DOUBLE_FACED_SCENARIOS = [
    scenario(
        "double-faced-card-transforms",
        ["712", "701.27"],
        "A double-faced card is cast and enters with its front face up. Transformed, "
        "it has its back face's name, colour, and power and toughness, but its mana "
        "value is still that of its front face's mana cost, so the gift gains 2 life, "
        "not 0.",
        [seat(["Forest"] * 5, [DAY, "Measuring Gift"]), seat()],
        [
            cast(0, DAY),
            resolve(),
            expect(
                battlefield=[
                    {"name": DAY, "power": 1, "toughness": 1, "colours": ["green"]}
                ],
                absent=[NIGHT],
            ),
            activate(0, DAY),
            resolve(),
            expect(
                battlefield=[
                    {"name": NIGHT, "power": 3, "toughness": 3, "colours": ["green"]}
                ],
                absent=[DAY],
            ),
            cast(0, "Measuring Gift"),
            resolve(),
            expect(life=[22, 20]),
        ],
    ),
    scenario(
        "copy-of-a-transformed-permanent",
        ["707.2", "712", "701.27"],
        "A copy of a transformed permanent copies only the face that is up, and has no "
        "other face: it has a mana value of 0, and it cannot transform. The original "
        "still can.",
        [
            seat(
                ["Island"] * 4 + ["Forest"] * 4,
                ["Clone", "Measuring Gift", "Measuring Gift"],
            ),
            seat([DAY, "Forest", "Forest", "Forest", "Forest"]),
        ],
        [
            activate(1, DAY),
            resolve(),
            cast(0, "Clone", *tapping("Island", "Island", "Island", "Island")),
            resolve(chosen(NIGHT)),
            expect(
                battlefield=[
                    {"name": NIGHT, "controller": 0, "power": 3, "toughness": 3},
                    {"name": NIGHT, "controller": 1, "power": 3, "toughness": 3},
                ]
            ),
            cast(0, "Measuring Gift", target(NIGHT + " (player 0)")),
            resolve(),
            expect(life=[20, 20]),
            cast(0, "Measuring Gift", target(NIGHT + " (player 1)")),
            resolve(),
            expect(life=[22, 20]),
            activate(0, NIGHT + " (player 0)"),
            resolve(),
            activate(1, NIGHT + " (player 1)"),
            resolve(),
            expect(
                battlefield=[
                    {"name": NIGHT, "controller": 0, "power": 3, "toughness": 3},
                    {"name": DAY, "controller": 1, "power": 1, "toughness": 1},
                ]
            ),
        ],
    ),
    scenario(
        "double-faced-card-in-a-graveyard",
        ["712", "400.7"],
        "A transformed permanent that is put into a graveyard is a new object there "
        "with only its front face's characteristics: a 1/1 that a spell for a creature "
        "card with power 1 or less may target.",
        [
            seat(
                [DAY, "Forest", "Forest", "Mountain", "Swamp"],
                ["Lightning Bolt", "Small Remembrance"],
            ),
            seat(),
        ],
        [
            expect(cannot=[may(0, cast="Small Remembrance")]),
            activate(0, DAY, *tapping("Forest", "Forest")),
            resolve(),
            cast(0, "Lightning Bolt", target(NIGHT)),
            resolve(),
            expect(
                absent=[NIGHT],
                zones=[{"card": DAY, "zone": "graveyard"}],
                can=[may(0, cast="Small Remembrance")],
            ),
            cast(0, "Small Remembrance"),
            resolve(),
            expect(zones=[{"card": DAY, "zone": "hand"}]),
        ],
    ),
]

TOKEN_SCENARIOS = [
    scenario(
        "token-ceases-to-exist",
        ["111", "704.5d", "603.10a"],
        "A token that dies is put into the graveyard, so an ability that watches "
        "creatures die triggers, but it then ceases to exist and is in no graveyard. A "
        "token returned to a hand ceases to exist the same way.",
        [
            seat(
                ["Mourning Tester", "Plains", "Plains", "Mountain", "Island"],
                ["Raise the Alarm", "Lightning Bolt", "Recall Tester"],
            ),
            seat(),
        ],
        [
            cast(0, "Raise the Alarm", *tapping("Plains", "Plains")),
            resolve(),
            expect(battlefield=[{"name": "Soldier", "count": 2, "token": True}]),
            cast(0, "Lightning Bolt", target("Soldier")),
            resolve(),
            expect(
                stack=["ability of Mourning Tester"],
                graveyard=[2, 0],
                battlefield=[{"name": "Soldier", "count": 1}],
            ),
            resolve(),
            expect(life=[21, 20], stack=[]),
            cast(0, "Recall Tester", target("Soldier")),
            resolve(),
            expect(absent=["Soldier"], hand=[0, 0], graveyard=[3, 0], life=[21, 20]),
        ],
    ),
    scenario(
        "exiled-token-does-not-return",
        ["111", "610.3"],
        "A token exiled until another permanent leaves the battlefield ceases to exist "
        "in exile, so it does not return when that permanent leaves.",
        [
            seat(["Plains"] * 7, ["Raise the Alarm", "Oblivion Ring", "Disenchant"]),
            seat(),
        ],
        [
            cast(0, "Raise the Alarm"),
            resolve(),
            cast(0, "Oblivion Ring"),
            resolve(target("Soldier")),
            resolve(),
            expect(battlefield=[{"name": "Soldier", "count": 1}]),
            cast(0, "Disenchant"),
            resolve(),
            resolve(),
            expect(
                battlefield=[{"name": "Soldier", "count": 1}],
                absent=["Oblivion Ring"],
                stack=[],
            ),
        ],
    ),
    scenario(
        "token-that-is-a-copy",
        ["111", "707.2"],
        "A token made as a copy of a creature has the creature's copiable values: its "
        "name, its types, and its power and toughness. It is still a token.",
        [
            seat(
                ["Grizzly Bears", "Mourning Tester", "Island", "Island"],
                ["Mirror Tester"],
            ),
            seat(),
        ],
        [
            cast(0, "Mirror Tester", target("Grizzly Bears")),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Grizzly Bears",
                        "count": 1,
                        "token": True,
                        "power": 2,
                        "toughness": 2,
                        "types": ["creature"],
                        "subtypes": ["bear"],
                    },
                    {"name": "Grizzly Bears", "count": 1, "token": False},
                ]
            ),
        ],
    ),
    scenario(
        "copy-of-a-spell",
        ["707.10", "704.5e"],
        "A copy of a spell is put on the stack, not cast, and resolves like the spell. "
        "Once it has resolved it ceases to exist: it is put into no graveyard.",
        [seat(["Mountain", "Island"], ["Lightning Bolt", "Twin Tester"]), seat()],
        [
            cast(0, "Lightning Bolt", target("player 1")),
            cast(0, "Twin Tester"),
            resolve("no"),
            expect(stack=["Lightning Bolt", "Lightning Bolt"], graveyard=[1, 0]),
            resolve(),
            expect(life=[20, 17], stack=["Lightning Bolt"], graveyard=[1, 0]),
            resolve(),
            expect(life=[20, 14], stack=[], graveyard=[2, 0]),
        ],
    ),
]

COMMANDER_SCENARIOS = [
    scenario(
        "commander-tax",
        ["903.7", "903.8", "408", "704.6d"],
        "Each player in a Commander game starts at 40 life. A commander is cast from "
        "the command zone for 2 more generic mana for each earlier time it was cast "
        "from there, and a commander put into a graveyard goes back to the command "
        "zone. A cast from a hand costs no more and does not count.",
        [
            seat(["Forest"] * 14, commander="Tester Commander"),
            seat(
                ["Mountain", "Mountain", "Island"],
                ["Lightning Bolt", "Lightning Bolt", "Recall Tester"],
                commander="Second Commander",
            ),
        ],
        [
            expect(
                life=[40, 40],
                zones=[
                    {"card": "Tester Commander", "zone": "command"},
                    {"card": "Second Commander", "zone": "command"},
                ],
            ),
            cast(0, "Tester Commander"),
            resolve(),
            expect(battlefield=[{"name": "Forest", "tapped": True, "count": 2}]),
            cast(1, "Lightning Bolt", target("Tester Commander")),
            resolve(),
            expect(
                absent=["Tester Commander"],
                zones=[{"card": "Tester Commander", "zone": "command"}],
                graveyard=[0, 1],
            ),
            cast(0, "Tester Commander"),
            resolve(),
            expect(battlefield=[{"name": "Forest", "tapped": True, "count": 6}]),
            cast(1, "Recall Tester"),
            resolve(),
            expect(zones=[{"card": "Tester Commander", "zone": "hand"}]),
            cast(0, "Tester Commander"),
            resolve(),
            expect(battlefield=[{"name": "Forest", "tapped": True, "count": 8}]),
            cast(1, "Lightning Bolt", target("Tester Commander")),
            resolve(),
            expect(zones=[{"card": "Tester Commander", "zone": "command"}]),
            cast(0, "Tester Commander"),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Tester Commander"},
                    {"name": "Forest", "tapped": False, "count": 0},
                ]
            ),
        ],
    ),
    scenario(
        "commander-damage",
        ["903.10a", "704.6c"],
        "A player dealt 21 or more combat damage by one commander over the game loses, "
        "whatever the player's life. Combat damage from a creature that is not a "
        "commander does not count.",
        [
            seat(["Forest", "Towering Tester"], commander="Towering Commander"),
            seat(commander="Second Commander", life=60),
        ],
        [
            cast(0, "Towering Commander"),
            resolve(),
            begin(
                "declare_attackers",
                attack("Towering Commander"),
                attack("Towering Tester"),
            ),
            begin("declare_blockers"),
            begin("combat_damage"),
            expect(life=[40, 44], lost=[False, False]),
            end_combat(),
            begin(
                "declare_attackers",
                attack("Towering Commander"),
                attack("Towering Tester"),
            ),
            begin("declare_blockers"),
            begin("combat_damage"),
            expect(life=[40, 28], lost=[False, False]),
            end_combat(),
            begin("declare_attackers", attack("Towering Commander")),
            begin("declare_blockers"),
            begin("combat_damage"),
            expect(life=[40, 20], lost=[False, True]),
        ],
    ),
]

OTHER_FACE_SCENARIOS = [
    scenario(
        "modal-double-faced-land",
        ["712", "305.1"],
        "A modal double-faced card whose back face is a land may be played as that "
        "land, and it is the land drop of the turn. It enters with that face up.",
        [seat([], ["Valley Lesson"]), seat()],
        [
            expect(can=[may(0, play="Valley Lesson")]),
            {"play": {"player": 0, "card": "Valley Lesson", "back": True}},
            expect(
                battlefield=[{"name": "Valley Pool", "types": ["land"]}],
                absent=["Valley Lesson"],
                hand=[0, 0],
            ),
        ],
    ),
    scenario(
        "modal-double-faced-either-face",
        ["712", "601.2"],
        "A modal double-faced card is cast as either face. Cast as its back face it is "
        "that face on the stack and on the battlefield, with that face's mana value: "
        "the gift gains 5 life, not the front face's 1.",
        [
            seat(["Forest"] * 7, ["Brook Charm", "Brook Charm", "Measuring Gift"]),
            seat(),
        ],
        [
            {"cast": {"player": 0, "card": "Brook Charm", "back": True}},
            expect(stack=["Brook Giant"]),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Brook Giant",
                        "types": ["creature"],
                        "power": 5,
                        "toughness": 5,
                    }
                ],
                absent=["Brook Charm"],
            ),
            cast(0, "Measuring Gift"),
            resolve(),
            expect(life=[25, 20]),
            cast(0, "Brook Charm"),
            expect(stack=["Brook Charm"]),
            resolve(),
            expect(life=[28, 20], zones=[{"card": "Brook Charm", "zone": "graveyard"}]),
        ],
    ),
    scenario(
        "flip-card",
        ["710", "707.2", "701.27"],
        "A flipped permanent has its flipped half's name and power and toughness, and "
        "keeps the card's mana value. It is not double-faced, so it cannot transform, "
        "and a copy of it copies the flipped half.",
        [
            seat(
                ["Apprentice Tester", "Forest"] + ["Island"] * 5,
                ["Moonlit Turn", "Measuring Gift", "Clone"],
            ),
            seat(),
        ],
        [
            activate(0, "Apprentice Tester"),
            resolve(),
            expect(
                battlefield=[{"name": "Master Tester", "power": 3, "toughness": 3}],
                absent=["Apprentice Tester"],
            ),
            cast(0, "Moonlit Turn"),
            resolve(),
            expect(
                battlefield=[{"name": "Master Tester", "power": 3, "toughness": 3}],
                absent=["Apprentice Tester"],
            ),
            cast(0, "Measuring Gift"),
            resolve(),
            expect(life=[22, 20]),
            cast(0, "Clone"),
            resolve(chosen("Master Tester")),
            expect(
                battlefield=[
                    {"name": "Master Tester", "count": 2, "power": 3, "toughness": 3}
                ],
                absent=["Apprentice Tester"],
            ),
        ],
    ),
    scenario(
        "adventurer-card",
        ["716", "608.2"],
        "An Adventurer card cast as its Adventure is only the Adventure on the stack. "
        "As it resolves it is exiled, not put into the graveyard, and its owner may "
        "then cast it from exile as the creature.",
        [seat(["Forest"] * 4, ["Questing Tester"]), seat()],
        [
            {"cast": {"player": 0, "card": "Questing Tester", "back": True}},
            expect(stack=["Tester's Errand"]),
            resolve(),
            expect(
                life=[22, 20],
                zones=[{"card": "Questing Tester", "zone": "exile"}],
                graveyard=[0, 0],
                can=[may(0, cast="Questing Tester")],
            ),
            cast(0, "Questing Tester"),
            resolve(),
            expect(
                battlefield=[{"name": "Questing Tester", "power": 3, "toughness": 3}]
            ),
        ],
    ),
    scenario(
        "split-card",
        ["709", "202.3"],
        "Either half of a split card may be cast, and on the stack the spell is only "
        "that half: its mana value is 2, as the damage of an ability that counts it "
        "shows. In the graveyard the card has both halves' mana costs together, a mana "
        "value of 4.",
        [
            seat(
                ["Mountain", "Island", "Island", "Swamp"],
                ["Fire Tester", "Heavy Memory"],
                library=["Grizzly Bears"],
            ),
            seat(["Kaervek the Merciless"]),
        ],
        [
            expect(cannot=[may(0, cast="Heavy Memory")]),
            {
                "cast": {
                    "player": 0,
                    "card": "Fire Tester",
                    "back": True,
                    "choose": [target("player 0")],
                }
            },
            expect(stack=["ability of Kaervek the Merciless", "Ice Tester"]),
            resolve(),
            expect(life=[18, 20]),
            resolve(),
            expect(
                hand=[2, 0],
                zones=[{"card": "Fire Tester", "zone": "graveyard"}],
                can=[may(0, cast="Heavy Memory")],
            ),
            cast(0, "Heavy Memory", target("player 0")),
            resolve(times=2),
            expect(life=[17, 20], zones=[{"card": "Fire Tester", "zone": "hand"}]),
        ],
    ),
    scenario(
        "leveler-card",
        ["711", "613.4b", "702.87a"],
        "A leveler's level counters are put on at the time a sorcery could be cast, "
        "and each range of levels sets its base power and toughness and gives its "
        "abilities while the counters are in that range.",
        [seat(["Leveling Tester", "Plains", "Plains", "Plains"]), seat()],
        [
            expect(
                battlefield=[{"name": "Leveling Tester", "power": 1, "toughness": 1}]
            ),
            activate(0, "Leveling Tester"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Leveling Tester",
                        "power": 2,
                        "toughness": 2,
                        "not_keywords": ["flying"],
                    }
                ]
            ),
            activate(0, "Leveling Tester"),
            resolve(),
            expect(
                battlefield=[{"name": "Leveling Tester", "power": 2, "toughness": 2}]
            ),
            activate(0, "Leveling Tester"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Leveling Tester",
                        "power": 4,
                        "toughness": 4,
                        "keywords": ["flying"],
                        "counters": {"level": 3},
                    }
                ]
            ),
            begin("beginning_of_combat"),
            expect(cannot=[may(0, activate="Leveling Tester")]),
        ],
    ),
]

OTHER_KIND_SCENARIOS = [
    scenario(
        "class-levels",
        ["717.1", "717.2", "717.2a", "717.2d"],
        "A Class enters at level 1 and has only the abilities of that level. Each "
        "class level ability raises it one level, only when it is one level below and "
        "only as a sorcery, and the Class then has the abilities of the new level too; "
        "an ability that triggers as it reaches a level does so.",
        [
            seat(
                [
                    "Training Class",
                    "Grizzly Bears",
                    "Plains",
                    "Plains",
                    "Plains",
                    "Plains",
                    "Plains",
                ]
            ),
            seat(),
        ],
        [
            expect(
                battlefield=[
                    {
                        "name": "Grizzly Bears",
                        "power": 3,
                        "toughness": 2,
                        "not_keywords": ["vigilance"],
                    },
                    {"name": "Training Class", "level": 0},
                ]
            ),
            activate(0, "Training Class"),
            resolve(),
            expect(
                stack=["ability of Training Class"],
                battlefield=[
                    {"name": "Training Class", "level": 2},
                    {"name": "Grizzly Bears", "power": 3, "keywords": ["vigilance"]},
                ],
            ),
            resolve(),
            expect(life=[23, 20]),
            begin("beginning_of_combat"),
            expect(cannot=[may(0, activate="Training Class")]),
            begin("postcombat_main"),
            activate(0, "Training Class"),
            resolve(),
            expect(
                stack=[],
                battlefield=[
                    {"name": "Training Class", "level": 3},
                    {"name": "Grizzly Bears", "power": 4, "toughness": 3},
                ],
                cannot=[may(0, activate="Training Class")],
            ),
        ],
    ),
    scenario(
        "meld",
        ["701.42a", "701.42b", "713.4", "713.5c", "713.8"],
        "To meld a pair, both are exiled and return as one permanent showing the "
        "melded face, whose mana value is the total of its two front faces'. When it "
        "leaves the battlefield, both cards go, so two cards are put into the "
        "graveyard.",
        [
            seat(
                ["Meld Tester", "Pair Tester", "Plains", "Plains", "Swamp"],
                ["Measured Ruin"],
            ),
            seat(),
        ],
        [
            activate(0, "Meld Tester"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Twinned Colossus",
                        "count": 1,
                        "power": 9,
                        "keywords": ["trample"],
                    }
                ],
                absent=["Meld Tester", "Pair Tester"],
            ),
            cast(0, "Measured Ruin"),
            resolve(),
            expect(
                life=[15, 20],
                absent=["Twinned Colossus"],
                graveyard=[3, 0],
                zones=[
                    held("Meld Tester", "graveyard"),
                    held("Pair Tester", "graveyard"),
                ],
            ),
        ],
    ),
    scenario(
        "siege-defeated",
        ["310.7", "310.12b", "118.9"],
        "A Siege whose last defense counter is removed stays on the battlefield while "
        "its ability for that counter waits to resolve. The ability exiles it, and its "
        "controller may then cast it transformed without paying its mana cost.",
        [seat(["Tester Siege", "Mountain"], ["Lightning Bolt"]), seat()],
        [
            cast(0, "Lightning Bolt", target("Tester Siege")),
            resolve(),
            expect(
                stack=["ability of Tester Siege"],
                battlefield=[{"name": "Tester Siege", "counters": {}}],
            ),
            resolve("yes"),
            expect(stack=["Siege Victor"], absent=["Tester Siege"]),
            resolve(),
            expect(
                battlefield=[{"name": "Siege Victor", "power": 4, "controller": 0}],
                graveyard=[1, 0],
            ),
        ],
    ),
    scenario(
        "day-and-night",
        ["732.1", "732.2a", "732.2b", "702.145a", "702.145c", "702.145d", "702.145f"],
        "A daybound permanent makes it day when neither is. As a turn's untap step "
        "begins, day becomes night if the previous turn's active player cast no spells "
        "in it, and night becomes day if they cast two or more. A daybound permanent "
        "transforms at night, a nightbound one at day, and a daybound card enters "
        "transformed at night.",
        [
            seat(
                ["Forest", "Forest", "Forest", "Forest"],
                ["Dawn Tester", "Dawn Tester", "Llanowar Elves"],
                library=["Forest", "Forest"],
            ),
            seat(library=["Forest", "Forest"]),
        ],
        [
            expect(time="neither"),
            cast(0, "Dawn Tester"),
            resolve(),
            expect(time="day", battlefield=[{"name": "Dawn Tester", "power": 2}]),
            turn(1),
            expect(time="day"),
            turn(0, until="precombat_main"),
            expect(
                time="night",
                battlefield=[{"name": "Dusk Tester", "power": 4}],
                absent=["Dawn Tester"],
            ),
            cast(0, "Llanowar Elves"),
            resolve(),
            cast(0, "Dawn Tester"),
            resolve(),
            expect(battlefield=[{"name": "Dusk Tester", "count": 2}]),
            turn(1, until="upkeep"),
            expect(
                time="day",
                battlefield=[{"name": "Dawn Tester", "count": 2}],
                absent=["Dusk Tester"],
            ),
        ],
    ),
]

SCENARIOS = (
    PLANESWALKER_SCENARIOS
    + BATTLE_SCENARIOS
    + SAGA_SCENARIOS
    + AURA_SCENARIOS
    + EQUIPMENT_SCENARIOS
    + DOUBLE_FACED_SCENARIOS
    + TOKEN_SCENARIOS
    + COMMANDER_SCENARIOS
    + OTHER_FACE_SCENARIOS
    + OTHER_KIND_SCENARIOS
)
