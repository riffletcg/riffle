"""The cards and scenarios for parts of the behaviour language.

They test the parts the first proof left untested.
"""

from helpers import (
    ANY_TARGET,
    CREATURE,
    PLAYER,
    YOUR_CREATURES,
    activate,
    attack,
    begin,
    card,
    cast,
    chosen,
    creature,
    end_turn,
    expect,
    gain,
    held,
    kw,
    may,
    play,
    resolve,
    scenario,
    seat,
    spell,
    static,
    target,
    triggered,
    turn,
)

IN_GRAVEYARD = {"objects": {"zone": "graveyard"}}
ON_STACK = {"objects": {"zone": "stack"}}


def ability(cost, effects, targets=(), **more):
    """Write an activated ability."""
    found = {"kind": "activated", "cost": cost, "effects": effects, **more}
    if targets:
        found["targets"] = list(targets)
    return found


def damage(amount, to=None):
    """Write damage to the first target, or to what is selected."""
    return {"damage": {"amount": amount, "to": to or {"target": 0}}}


COSTS = [
    card("instant", "Scaling Blast", "{X}{R}", [spell([ANY_TARGET], [damage("x")])]),
    card(
        "instant",
        "Graveyard Appraisal",
        "{W}",
        [spell([IN_GRAVEYARD], [gain({"mana_value": {"target": 0}})])],
    ),
    card(
        "artifact",
        "Stoked Furnace",
        "{2}",
        [ability({"mana": "{X}", "tap": True}, [damage("x")], [ANY_TARGET])],
    ),
    dict(
        name="Twofold Adept",
        type="Creature — Human Wizard",
        cost="{W/U}{W/U}",
        types=["creature"],
        subtypes=["human", "wizard"],
        power=2,
        toughness=2,
    ),
    card("instant", "Pale Verdict", "{2/W}", [spell([], [gain(3)])]),
    card("instant", "Vital Dart", "{R/P}", [spell([ANY_TARGET], [damage(1)])]),
    dict(
        name="Snow-Covered Forest",
        type="Basic Snow Land — Forest",
        supertypes=["basic", "snow"],
        types=["land"],
        subtypes=["forest"],
    ),
    card("instant", "Rime Shard", "{S}", [spell([ANY_TARGET], [damage(1)])]),
    card(
        "artifact",
        "Ember Rod",
        "{1}",
        [ability({"tap": True}, [damage(1)], [ANY_TARGET])],
    ),
    card("artifact", "Winding Clock", "{1}", [ability({"untap": True}, [gain(1)])]),
    creature(
        "Bursting Imp",
        "{B}",
        1,
        1,
        ability(
            {"sacrifice": "this"},
            [{"lose_life": {"who": {"target": 0}, "amount": 2}}],
            [PLAYER],
        ),
        subtypes=("imp",),
    ),
    creature(
        "Hungry Altar-Keeper",
        "{1}{B}",
        2,
        2,
        ability(
            {"sacrifice": {"choose": {"types": ["creature"], "other": True}}},
            [{"put_counters": {"what": "this", "counter": "+1/+1"}}],
        ),
        subtypes=("cleric",),
    ),
    card("artifact", "Costly Tome", "{2}", [ability({"life": 2}, [{"draw": {}}])]),
    card("artifact", "Scrap Sifter", "{1}", [ability({"discard": {}}, [gain(2)])]),
    creature(
        "Shoreline Drifter",
        "{3}{U}",
        3,
        3,
        ability({"mana": "{U}", "discard_this": True}, [{"draw": {}}], zone="hand"),
        subtypes=("fish",),
    ),
    creature(
        "Ashen Remnant",
        "{1}{R}",
        2,
        1,
        ability({"exile_this": True}, [damage(1)], [ANY_TARGET], zone="graveyard"),
        subtypes=("spirit",),
    ),
    card(
        "artifact",
        "Bone Ledger",
        "{1}",
        [ability({"exile": {"count": 2}}, [{"draw": {}}])],
    ),
    dict(
        name="Chorus Banner",
        type="Enchantment",
        cost="{1}{W}",
        types=["enchantment"],
        abilities=[
            ability(
                {"tap_others": {"count": 2, "filter": {"types": ["creature"]}}},
                [gain(3)],
            )
        ],
    ),
    card(
        "artifact",
        "Ferry Bell",
        "{1}",
        [
            ability(
                {"return_to_hand": {"filter": {"types": ["creature"]}}}, [{"draw": {}}]
            )
        ],
    ),
    card(
        "artifact",
        "Charged Coil",
        "{2}",
        [
            ability(
                {"remove_counters": {"counter": "charge"}}, [damage(1)], [ANY_TARGET]
            )
        ],
    ),
    creature(
        "Self-Flayer",
        "{1}{B}",
        2,
        2,
        ability({"put_counters": {"counter": "-1/-1"}}, [gain(2)]),
        subtypes=("horror",),
    ),
    card(
        "sorcery",
        "Reckless Study",
        "{1}{R}",
        [
            {"kind": "additional_cost", "name": "discard", "cost": {"discard": {}}},
            spell([], [{"draw": {"count": 2}}]),
        ],
    ),
    card(
        "instant",
        "Kindled Bolt",
        "{R}",
        [
            {
                "kind": "additional_cost",
                "name": "stoked",
                "cost": {"mana": "{2}"},
                "optional": True,
            },
            spell(
                [ANY_TARGET],
                [
                    {
                        "if": {
                            "condition": {"cast_with": "stoked"},
                            "then": [damage(4)],
                            "otherwise": [damage(2)],
                        }
                    }
                ],
            ),
        ],
    ),
    creature(
        "Bolstered Recruit",
        "{W}",
        1,
        1,
        {
            "kind": "additional_cost",
            "name": "bolstered",
            "cost": {"mana": "{1}{W}"},
            "optional": True,
        },
        static(
            {
                "replacement": {
                    "event": {"move": {"what": "this", "to": "battlefield"}},
                    "with": {"counters": {"kind": "+1/+1", "count": 2}},
                }
            },
            condition={"cast_with": "bolstered"},
        ),
        triggered(
            {"moves": {"what": "this", "to": "battlefield"}},
            gain(3),
            condition={"cast_with": "bolstered"},
        ),
        subtypes=("soldier",),
    ),
    card(
        "instant",
        "Force of Denial",
        "{3}{U}{U}",
        [
            {
                "kind": "alternative_cost",
                "name": "pitch",
                "cost": {
                    "life": 1,
                    "exile": {"filter": {"zone": "hand", "colours": ["blue"]}},
                },
            },
            spell([ON_STACK], [{"counter": {"what": {"target": 0}}}]),
        ],
    ),
    card(
        "artifact",
        "Spellwright's Seal",
        "{2}",
        [static({"cost_reduction": {"spells": {"controller": "you"}, "mana": "{1}"}})],
    ),
    card(
        "artifact",
        "Brittle Prism",
        "{1}",
        [
            static(
                {"cost_reduction": {"spells": {"controller": "you"}, "mana": "{1}"}}
            ),
            ability(
                {"tap": True, "sacrifice": "this"}, [{"add_mana": {"mana": "{any}"}}]
            ),
        ],
    ),
]

COST_SCENARIOS = [
    scenario(
        "x-in-a-mana-cost",
        ["107.3", "202.3e", "601.2b", "601.2f"],
        "A player chooses 3 for the X of a spell that costs {X}{R} and pays four mana. "
        "On the stack the spell's mana value is 4, which an ability that deals damage "
        "equal to it shows, and the spell deals 3 damage. In the graveyard its X is 0 "
        "and its mana value is 1.",
        [
            seat(
                ["Mountain", "Mountain", "Mountain", "Mountain", "Plains"],
                ["Scaling Blast", "Graveyard Appraisal"],
            ),
            seat(["Kaervek the Merciless"]),
        ],
        [
            cast(
                0,
                "Scaling Blast",
                {"number": 3},
                target("player 1"),
                target("player 0"),
            ),
            expect(
                stack=["ability of Kaervek the Merciless", "Scaling Blast"],
                battlefield=[
                    {"name": "Mountain", "count": 4, "tapped": True},
                    {"name": "Plains", "tapped": False},
                ],
            ),
            resolve(),
            expect(life=[16, 20]),
            resolve(),
            expect(life=[16, 17], zones=[held("Scaling Blast", "graveyard")]),
            cast(0, "Graveyard Appraisal", target("player 0")),
            resolve(),
            expect(life=[15, 17]),
            resolve(),
            expect(life=[16, 17], stack=[]),
        ],
    ),
    scenario(
        "x-in-an-activation-cost",
        ["107.3", "602.2b"],
        "An ability that costs {X} and tapping its source is activated with X as 3: "
        "three lands are tapped for it, and it deals 3 damage.",
        [seat(["Stoked Furnace", "Mountain", "Mountain", "Mountain"]), seat()],
        [
            activate(0, "Stoked Furnace", {"number": 3}, target("player 1")),
            expect(
                battlefield=[
                    {"name": "Mountain", "count": 3, "tapped": True},
                    {"name": "Stoked Furnace", "tapped": True},
                ],
                cannot=[may(0, activate="Stoked Furnace")],
            ),
            resolve(),
            expect(life=[20, 17]),
        ],
    ),
    scenario(
        "hybrid-mana",
        ["107.4e", "202.2", "601.2f"],
        "Each {W/U} in a cost is paid with one white or one blue mana and with no "
        "other. A Mountain and a Plains cannot pay for two of them; with an Island as "
        "well the Plains and the Island pay and the Mountain stays untapped. The "
        "creature is both white and blue.",
        [seat(["Mountain", "Plains"], ["Twofold Adept", "Island"]), seat()],
        [
            expect(cannot=[may(0, cast="Twofold Adept")]),
            play(0, "Island"),
            expect(can=[may(0, cast="Twofold Adept")]),
            cast(0, "Twofold Adept"),
            expect(
                stack=["Twofold Adept"],
                battlefield=[
                    {"name": "Mountain", "tapped": False},
                    {"name": "Plains", "tapped": True},
                    {"name": "Island", "tapped": True},
                ],
            ),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Twofold Adept", "colours": ["white", "blue"], "power": 2}
                ]
            ),
        ],
    ),
    scenario(
        "monocoloured-hybrid-mana",
        ["107.4e", "202.3f", "601.2f"],
        "A {2/W} is paid with one white mana or with two mana of any kind, as its "
        "controller chooses, and one mana that is not white cannot pay it. The spell's "
        "mana value counts the symbol as 2 however it was paid, which an ability that "
        "deals damage equal to it shows.",
        [
            seat(["Mountain", "Mountain", "Plains"], ["Pale Verdict", "Pale Verdict"]),
            seat(["Kaervek the Merciless", "Mountain"], ["Pale Verdict"]),
        ],
        [
            expect(cannot=[may(1, cast="Pale Verdict")]),
            cast(0, "Pale Verdict", {"way": 1}, target("player 0")),
            expect(
                battlefield=[
                    {"name": "Mountain", "controller": 0, "count": 2, "tapped": True},
                    {"name": "Plains", "tapped": False},
                ]
            ),
            resolve(times=2),
            expect(life=[21, 20]),
            cast(0, "Pale Verdict", target("player 0")),
            expect(battlefield=[{"name": "Plains", "tapped": True}]),
            resolve(),
            expect(life=[19, 20]),
            resolve(),
            expect(life=[22, 20], stack=[]),
        ],
    ),
    scenario(
        "phyrexian-mana",
        ["107.4f", "119.4", "601.2f"],
        "A {R/P} is paid with one red mana or with 2 life. A player at 3 life pays for "
        "one spell with a Mountain and for a second with 2 life, and at 1 life cannot "
        "pay for a third.",
        [
            seat(["Mountain"], ["Vital Dart", "Vital Dart", "Vital Dart"], life=3),
            seat(),
        ],
        [
            cast(0, "Vital Dart", target("player 1")),
            expect(life=[3, 20], battlefield=[{"name": "Mountain", "tapped": True}]),
            cast(0, "Vital Dart", target("player 1")),
            expect(
                life=[1, 20],
                stack=["Vital Dart", "Vital Dart"],
                cannot=[may(0, cast="Vital Dart")],
            ),
            resolve(times=2),
            expect(life=[1, 18]),
        ],
    ),
    scenario(
        "snow-mana",
        ["107.4h", "106.3"],
        "A {S} is paid only with mana a snow source made. A player with one green mana "
        "in the pool, a Forest, and a snow Forest pays it by tapping the snow Forest; "
        "the mana in the pool and the other Forest cannot pay for a second.",
        [
            seat(
                ["Forest", "Snow-Covered Forest"],
                ["Rime Shard", "Rime Shard"],
                mana="{G}",
            ),
            seat(),
        ],
        [
            cast(0, "Rime Shard", target("player 1")),
            expect(
                pool=[1, 0],
                stack=["Rime Shard"],
                battlefield=[
                    {
                        "name": "Snow-Covered Forest",
                        "tapped": True,
                        "supertypes": ["basic", "snow"],
                    },
                    {"name": "Forest", "tapped": False},
                ],
                cannot=[may(0, cast="Rime Shard")],
            ),
            resolve(),
            expect(life=[20, 19]),
        ],
    ),
    scenario(
        "tap-cost-and-summoning-sickness",
        ["302.6", "602.5a", "118.3"],
        "A creature that came under its controller's control this turn cannot pay a "
        "cost that taps it; an artifact that is not a creature can. Once tapped, the "
        "artifact cannot pay the cost again.",
        [
            seat(
                ["Mountain", "Mountain", "Mountain", "Mountain"],
                ["Prodigal Pyromancer", "Ember Rod"],
            ),
            seat(),
        ],
        [
            cast(0, "Prodigal Pyromancer"),
            resolve(),
            cast(0, "Ember Rod"),
            resolve(),
            expect(
                cannot=[may(0, activate="Prodigal Pyromancer")],
                can=[may(0, activate="Ember Rod")],
            ),
            activate(0, "Ember Rod", target("player 1")),
            expect(
                battlefield=[{"name": "Ember Rod", "tapped": True}],
                cannot=[may(0, activate="Ember Rod")],
            ),
            resolve(),
            expect(life=[20, 19]),
        ],
    ),
    scenario(
        "untap-cost",
        ["107.6", "118.3"],
        "A cost of untapping a permanent can be paid only while the permanent is "
        "tapped.",
        [seat([{"card": "Winding Clock", "tapped": True}]), seat(["Winding Clock"])],
        [
            expect(
                can=[may(0, activate="Winding Clock")],
                cannot=[may(1, activate="Winding Clock")],
            ),
            activate(0, "Winding Clock"),
            expect(
                battlefield=[{"name": "Winding Clock", "count": 2, "tapped": False}],
                stack=["ability of Winding Clock"],
                cannot=[may(0, activate="Winding Clock")],
            ),
            resolve(),
            expect(life=[21, 20]),
        ],
    ),
    scenario(
        "sacrifice-as-a-cost",
        ["118.3", "602.2b", "701.21a", "113.7a"],
        "A permanent sacrificed to pay a cost is gone as soon as the ability is "
        "activated, and the ability still resolves without its source. A player "
        "sacrifices only permanents that player controls, so with no other creature of "
        "the player's own the cost cannot be paid.",
        [
            seat(["Hungry Altar-Keeper", "Bursting Imp", "Bursting Imp"]),
            seat(["Grizzly Bears"]),
        ],
        [
            activate(0, "Bursting Imp", target("player 1")),
            expect(
                battlefield=[{"name": "Bursting Imp", "count": 1}],
                stack=["ability of Bursting Imp"],
                zones=[held("Bursting Imp", "graveyard")],
                life=[20, 20],
            ),
            resolve(),
            expect(life=[20, 18]),
            activate(0, "Hungry Altar-Keeper"),
            expect(
                absent=["Bursting Imp"],
                stack=["ability of Hungry Altar-Keeper"],
                battlefield=[
                    {"name": "Hungry Altar-Keeper", "power": 2, "toughness": 2},
                    {"name": "Grizzly Bears", "controller": 1},
                ],
                cannot=[may(0, activate="Hungry Altar-Keeper")],
            ),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Hungry Altar-Keeper",
                        "power": 3,
                        "toughness": 3,
                        "counters": {"+1/+1": 1},
                    }
                ]
            ),
        ],
    ),
    scenario(
        "life-as-a-cost",
        ["119.4", "118.3", "704.5a"],
        "A player may pay life only up to the life the player has. At 4 life a cost of "
        "2 life is paid twice, the second time leaving the player at 0, who then "
        "loses; at 1 life it cannot be paid.",
        [
            seat(["Costly Tome"], library=["Forest", "Forest"], life=4),
            seat(["Costly Tome"], life=1),
        ],
        [
            expect(cannot=[may(1, activate="Costly Tome")]),
            activate(0, "Costly Tome"),
            expect(
                life=[2, 1],
                stack=["ability of Costly Tome"],
                can=[may(0, activate="Costly Tome")],
            ),
            activate(0, "Costly Tome"),
            expect(life=[0, 1], lost=[True, False]),
        ],
    ),
    scenario(
        "discard-as-a-cost",
        ["118.3", "602.2b", "701.9a"],
        "A card in hand has an ability that costs {U} and discarding that card; "
        "another permanent's ability costs discarding any card. Each cost is paid as "
        "the ability is activated, and with no card in hand the second cannot be paid.",
        [
            seat(
                ["Scrap Sifter", "Island"],
                ["Shoreline Drifter", "Grizzly Bears"],
                library=["Forest"],
            ),
            seat(),
        ],
        [
            activate(0, "Shoreline Drifter"),
            expect(
                stack=["ability of Shoreline Drifter"],
                hand=[1, 0],
                zones=[held("Shoreline Drifter", "graveyard")],
                battlefield=[{"name": "Island", "tapped": True}],
            ),
            resolve(),
            expect(hand=[2, 0]),
            activate(0, "Scrap Sifter", chosen("Grizzly Bears")),
            expect(hand=[1, 0], zones=[held("Grizzly Bears", "graveyard")]),
            activate(0, "Scrap Sifter"),
            expect(
                hand=[0, 0],
                cannot=[may(0, activate="Scrap Sifter")],
                stack=["ability of Scrap Sifter", "ability of Scrap Sifter"],
            ),
            resolve(times=2),
            expect(life=[24, 20]),
        ],
    ),
    scenario(
        "exile-as-a-cost",
        ["118.3", "602.2b"],
        "A card in a graveyard has an ability that costs exiling that card; a "
        "permanent's ability costs exiling two cards from its controller's graveyard. "
        "An opponent's graveyard does not pay it.",
        [
            seat(
                ["Bone Ledger"],
                graveyard=["Ashen Remnant", "Grizzly Bears", "Forest"],
                library=["Forest"],
            ),
            seat(graveyard=["Mountain", "Mountain"]),
        ],
        [
            activate(0, "Ashen Remnant", target("player 1")),
            expect(
                zones=[held("Ashen Remnant", "exile")],
                stack=["ability of Ashen Remnant"],
            ),
            resolve(),
            expect(life=[20, 19]),
            activate(0, "Bone Ledger", chosen("Grizzly Bears")),
            expect(
                zones=[held("Grizzly Bears", "exile"), held("Mountain", "graveyard")],
                cannot=[may(0, activate="Bone Ledger")],
            ),
            resolve(),
            expect(hand=[1, 0]),
        ],
    ),
    scenario(
        "tapping-other-permanents-as-a-cost",
        ["118.3", "302.6"],
        "A cost of tapping two untapped creatures the player controls cannot be paid "
        "with one, nor with an opponent's. A creature that came under the player's "
        "control this turn can be tapped for it, since the cost is not that creature's "
        "own.",
        [
            seat(
                ["Chorus Banner", "Grizzly Bears", "Forest", "Forest"],
                ["Grizzly Bears"],
            ),
            seat(["Grizzly Bears"]),
        ],
        [
            expect(cannot=[may(0, activate="Chorus Banner")]),
            cast(0, "Grizzly Bears"),
            resolve(),
            activate(0, "Chorus Banner", chosen("Grizzly Bears (player 0)")),
            expect(
                battlefield=[
                    {
                        "name": "Grizzly Bears",
                        "controller": 0,
                        "count": 2,
                        "tapped": True,
                    },
                    {
                        "name": "Grizzly Bears",
                        "controller": 1,
                        "count": 1,
                        "tapped": False,
                    },
                ],
                cannot=[may(0, activate="Chorus Banner")],
            ),
            resolve(),
            expect(life=[23, 20]),
        ],
    ),
    scenario(
        "returning-a-permanent-as-a-cost",
        ["118.3", "400.7"],
        "A cost of returning a creature the player controls to its owner's hand is "
        "paid as the ability is activated. The card in hand is a new object without "
        "the counter it had.",
        [
            seat(
                [
                    "Ferry Bell",
                    {"card": "Grizzly Bears", "counters": {"+1/+1": 1}},
                    "Forest",
                    "Forest",
                ],
                library=["Forest"],
            ),
            seat(["Grizzly Bears"]),
        ],
        [
            activate(0, "Ferry Bell"),
            expect(
                hand=[1, 0],
                stack=["ability of Ferry Bell"],
                zones=[held("Grizzly Bears", "hand")],
                battlefield=[{"name": "Grizzly Bears", "count": 1, "controller": 1}],
                cannot=[may(0, activate="Ferry Bell")],
            ),
            resolve(),
            expect(hand=[2, 0]),
            cast(0, "Grizzly Bears"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Grizzly Bears",
                        "controller": 0,
                        "power": 2,
                        "toughness": 2,
                        "counters": {},
                    }
                ]
            ),
        ],
    ),
    scenario(
        "counters-as-a-cost",
        ["118.3", "602.2b", "704.5f"],
        "A cost of removing a counter can be paid once for each counter there is. A "
        "cost of putting a -1/-1 counter on a creature is paid even when it leaves the "
        "creature with no toughness: the creature is then put into the graveyard, and "
        "the abilities still resolve.",
        [
            seat([{"card": "Charged Coil", "counters": {"charge": 2}}, "Self-Flayer"]),
            seat(),
        ],
        [
            activate(0, "Charged Coil", target("player 1")),
            expect(battlefield=[{"name": "Charged Coil", "counters": {"charge": 1}}]),
            activate(0, "Charged Coil", target("player 1")),
            expect(
                battlefield=[{"name": "Charged Coil", "counters": {}}],
                cannot=[may(0, activate="Charged Coil")],
            ),
            resolve(times=2),
            expect(life=[20, 18]),
            activate(0, "Self-Flayer"),
            expect(
                battlefield=[
                    {
                        "name": "Self-Flayer",
                        "power": 1,
                        "toughness": 1,
                        "counters": {"-1/-1": 1},
                    }
                ]
            ),
            activate(0, "Self-Flayer"),
            expect(
                absent=["Self-Flayer"],
                zones=[held("Self-Flayer", "graveyard")],
                stack=["ability of Self-Flayer", "ability of Self-Flayer"],
            ),
            resolve(times=2),
            expect(life=[24, 18]),
        ],
    ),
    scenario(
        "additional-cost-required",
        ["118.8", "601.2a", "601.2h", "118.3"],
        "A spell costs discarding a card as well as its mana. The spell is on the "
        "stack while its costs are paid, so it is not a card in hand that could be "
        "discarded: as the only card in hand it cannot be cast, and with one other "
        "card it can.",
        [
            seat(
                ["Mountain", "Mountain", "Costly Tome"],
                ["Reckless Study"],
                library=["Forest", "Island", "Swamp"],
            ),
            seat(),
        ],
        [
            expect(cannot=[may(0, cast="Reckless Study")]),
            activate(0, "Costly Tome"),
            resolve(),
            expect(hand=[2, 0], can=[may(0, cast="Reckless Study")]),
            cast(0, "Reckless Study"),
            expect(
                hand=[0, 0],
                stack=["Reckless Study"],
                zones=[held("Forest", "graveyard")],
            ),
            resolve(),
            expect(hand=[2, 0], zones=[held("Reckless Study", "graveyard")]),
        ],
    ),
    scenario(
        "additional-cost-optional",
        ["118.8", "601.2b", "601.2f", "608.2c"],
        "A spell may be cast with an additional cost of {2}, chosen as it is cast. "
        "Cast with it, the spell costs three mana and deals 4 damage; cast without, it "
        "costs one and deals 2.",
        [
            seat(
                ["Mountain", "Mountain", "Mountain", "Mountain"],
                ["Kindled Bolt", "Kindled Bolt"],
            ),
            seat(),
        ],
        [
            cast(0, "Kindled Bolt", "yes", target("player 1")),
            expect(battlefield=[{"name": "Mountain", "count": 3, "tapped": True}]),
            resolve(),
            expect(life=[20, 16]),
            cast(0, "Kindled Bolt", "no", target("player 1")),
            expect(battlefield=[{"name": "Mountain", "count": 4, "tapped": True}]),
            resolve(),
            expect(life=[20, 14]),
        ],
    ),
    scenario(
        "additional-cost-remembered-by-a-permanent",
        ["118.8", "601.2b", "614.1c", "603.4"],
        "A creature spell is cast with an optional additional cost. The permanent it "
        "becomes knows the cost was paid: it enters with two +1/+1 counters, and its "
        "ability that triggers only if the cost was paid triggers. Cast without the "
        "cost, it has neither.",
        [
            seat(
                ["Plains", "Plains", "Plains", "Plains"],
                ["Bolstered Recruit", "Bolstered Recruit"],
            ),
            seat(),
        ],
        [
            cast(0, "Bolstered Recruit", "no"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Bolstered Recruit",
                        "count": 1,
                        "power": 1,
                        "toughness": 1,
                        "counters": {},
                    }
                ],
                stack=[],
                life=[20, 20],
            ),
            cast(0, "Bolstered Recruit", "yes"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Bolstered Recruit",
                        "count": 1,
                        "power": 3,
                        "toughness": 3,
                        "counters": {"+1/+1": 2},
                    },
                    {"name": "Plains", "count": 4, "tapped": True},
                ],
                stack=["ability of Bolstered Recruit"],
            ),
            resolve(),
            expect(life=[23, 20]),
        ],
    ),
    scenario(
        "alternative-cost-without-mana",
        ["118.9", "601.2a", "601.2f", "601.2h"],
        "A spell may be cast by paying 1 life and exiling a blue card from hand in "
        "place of its mana cost. The spell itself is on the stack by then and cannot "
        "be the card exiled, so with no other blue card in hand it cannot be cast.",
        [
            seat(["Mountain"], ["Lightning Bolt"]),
            seat(hand=["Force of Denial", "Force of Denial", "Grizzly Bears"]),
        ],
        [
            cast(0, "Lightning Bolt", target("player 1")),
            cast(1, "Force of Denial", alternative="pitch"),
            expect(
                life=[20, 19],
                stack=["Force of Denial", "Lightning Bolt"],
                hand=[0, 1],
                zones=[held("Force of Denial", "exile")],
            ),
            resolve(),
            expect(
                stack=[], life=[20, 19], zones=[held("Lightning Bolt", "graveyard")]
            ),
        ],
    ),
    scenario(
        "alternative-cost-cannot-be-paid",
        ["118.9", "118.3", "601.2a"],
        "The same spell with only a green card beside it in hand cannot be cast for "
        "its alternative cost: the green card is not blue, and the spell cannot be "
        "exiled to pay for itself.",
        [
            seat(["Mountain"], ["Lightning Bolt"]),
            seat(hand=["Force of Denial", "Grizzly Bears"]),
        ],
        [
            cast(0, "Lightning Bolt", target("player 1")),
            expect(cannot=[may(1, cast="Force of Denial")]),
            resolve(),
            expect(life=[20, 17]),
        ],
    ),
    scenario(
        "cost-increase-and-reduction",
        ["118.7", "601.2f"],
        "A spell's total cost is its mana cost with every increase added and then "
        "every reduction taken off. A spell that costs {R} under one effect that adds "
        "{1} and one that takes {1} off costs {R}. A reduction of generic mana takes "
        "nothing off coloured mana: a spell that costs {G} still needs green mana "
        "under two reductions.",
        [
            seat(["Mountain", "Spellwright's Seal"], ["Lightning Bolt"]),
            seat(
                [
                    "Sphere of Resistance",
                    "Spellwright's Seal",
                    "Spellwright's Seal",
                    "Mountain",
                ],
                ["Lightning Bolt", "Giant Growth"],
            ),
        ],
        [
            expect(
                can=[may(0, cast="Lightning Bolt"), may(1, cast="Lightning Bolt")],
                cannot=[may(1, cast="Giant Growth")],
            ),
            cast(0, "Lightning Bolt", target("player 1")),
            cast(1, "Lightning Bolt", target("player 0")),
            expect(pool=[0, 0], stack=["Lightning Bolt", "Lightning Bolt"]),
            resolve(times=2),
            expect(life=[17, 17]),
        ],
    ),
    scenario(
        "total-cost-locked-in",
        ["601.2f", "601.2g", "601.2h", "605.3a"],
        "A spell's total cost is fixed before mana abilities are activated to pay it. "
        "The artifact that makes the spell cost {1} less is sacrificed for the one "
        "mana the spell then costs, and the cost does not go back up when the artifact "
        "is gone.",
        [seat(["Brittle Prism"], ["Grizzly Bears"]), seat()],
        [
            cast(0, "Grizzly Bears", {"tap": "Brittle Prism"}, {"colour": "G"}),
            expect(
                stack=["Grizzly Bears"],
                pool=[0, 0],
                absent=["Brittle Prism"],
                zones=[held("Brittle Prism", "graveyard")],
            ),
            resolve(),
            expect(battlefield=[{"name": "Grizzly Bears", "controller": 0}]),
        ],
    ),
]


def enchantment(name, cost, abilities, subtypes=()):
    """Write an enchantment card."""
    kinds = " ".join(subtype.title() for subtype in subtypes)
    return dict(
        name=name,
        type=f"Enchantment — {kinds}" if subtypes else "Enchantment",
        cost=cost,
        types=["enchantment"],
        subtypes=list(subtypes),
        abilities=list(abilities),
    )


def replacement(event, instead, **more):
    """Write a static ability that replaces an event."""
    return static({"replacement": {"event": event, "with": instead}}, **more)


def modal(name, cost, at_least, at_most, modes, kind="instant"):
    """Write an instant or sorcery whose controller chooses among its modes."""
    choices = [
        {"targets": list(targets), "effects": effects} for targets, effects in modes
    ]
    found = {
        "kind": "spell",
        "modes": {"at_least": at_least, "at_most": at_most, "modes": choices},
    }
    return card(kind, name, cost, [found])


def mode(number):
    """Answer a choice of a mode by its place."""
    return {"number": number}


def order(name):
    """Answer which of a player's triggered abilities goes on the stack next."""
    return {"order": name}


THIS_ENTERS = {"move": {"what": "this", "to": "battlefield"}}
EACH_UPKEEP = {"begins": {"step": "upkeep"}}
EXILE_TARGET = [{"exile": {"what": {"target": 0}}}]


def pump_each(power, toughness, **more):
    """Write a power and toughness change to each creature its controller controls."""
    return {
        "affects": YOUR_CREATURES,
        "modify": [{"add_power_toughness": [power, toughness]}],
        **more,
    }


def rewording(name, word, to):
    """Write an instant that changes one word of a permanent's text for good."""
    change = {
        "continuous": {
            "affects": {"target": 0},
            "modify": [{"change_text": {"from": word, "to": to}}],
            "duration": "forever",
        }
    }
    return card("instant", name, "{U}", [spell([{"objects": {}}], [change])])


AMOUNTS = [
    card(
        "artifact",
        "Measured Banner",
        "{3}",
        [static({"continuous": pump_each({"mana_value": "it"}, 0)})],
    ),
    card(
        "sorcery",
        "Self-Reckoning",
        "{1}{R}",
        [
            spell(
                [],
                [
                    {
                        "for_each": {
                            "what": {"each": {"types": ["creature"]}},
                            "effects": [damage({"power": "it"}, "it")],
                        }
                    }
                ],
            )
        ],
    ),
    card(
        "instant",
        "Lasting Measure",
        "{W}",
        [spell([], [{"continuous": pump_each({"toughness": "it"}, 0)}])],
    ),
    creature("Thick-Hided Ox", "{1}{G}", 1, 3, subtypes=("ox",)),
    creature("Bristling Boar", "{2}{R}", 3, 2, subtypes=("boar",)),
]

AMOUNT_SCENARIOS = [
    scenario(
        "static-amount-for-each-creature",
        ["604.2", "611.3a", "613.4c"],
        "Each creature its controller controls gets +X/+0, where X is that creature's "
        "own mana value. A creature with mana value 2 gets +2/+0 and one with mana "
        "value 1 gets +1/+0; the artifact's own mana value of 3 plays no part, and the "
        "opponent's creature gets nothing.",
        [
            seat(["Measured Banner", "Grizzly Bears", "Raging Goblin"]),
            seat(["Grizzly Bears"]),
        ],
        [
            expect(
                battlefield=[
                    {
                        "name": "Grizzly Bears",
                        "controller": 0,
                        "power": 4,
                        "toughness": 2,
                    },
                    {"name": "Raging Goblin", "power": 2, "toughness": 1},
                    {
                        "name": "Grizzly Bears",
                        "controller": 1,
                        "power": 2,
                        "toughness": 2,
                    },
                ]
            ),
        ],
    ),
    scenario(
        "for-each-works-out-each-amount",
        ["608.2c", "608.2h"],
        "A spell deals damage to each creature equal to that creature's power, worked "
        "out for each creature in turn. A 2/2 and a 3/2 are dealt lethal damage; a 1/3 "
        "is dealt 1 and survives.",
        [
            seat(["Mountain", "Mountain", "Thick-Hided Ox"], ["Self-Reckoning"]),
            seat(["Grizzly Bears", "Bristling Boar"]),
        ],
        [
            cast(0, "Self-Reckoning"),
            resolve(),
            expect(
                absent=["Grizzly Bears", "Bristling Boar"],
                graveyard=[1, 2],
                battlefield=[{"name": "Thick-Hided Ox", "damage": 1}],
            ),
        ],
    ),
    scenario(
        "resolved-amounts-fixed-for-each-creature",
        ["608.2h", "611.2c"],
        "A spell gives each creature its controller controls +X/+0 until end of turn, "
        "where X is that creature's toughness as the spell resolves. A 1/3 gets +3/+0 "
        "and a 2/2 gets +2/+0. When the 1/3 later gets +3/+3, its bonus stays +3/+0.",
        [
            seat(
                ["Plains", "Forest", "Thick-Hided Ox", "Grizzly Bears"],
                ["Lasting Measure", "Giant Growth"],
            ),
            seat(),
        ],
        [
            cast(0, "Lasting Measure"),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Thick-Hided Ox", "power": 4, "toughness": 3},
                    {"name": "Grizzly Bears", "power": 4, "toughness": 2},
                ]
            ),
            cast(0, "Giant Growth", target("Thick-Hided Ox")),
            resolve(),
            expect(
                battlefield=[{"name": "Thick-Hided Ox", "power": 7, "toughness": 6}]
            ),
        ],
    ),
]

TEXT = [
    creature(
        "Crimson Ward Knight",
        "{1}{W}",
        2,
        3,
        {"kind": "keyword", "keyword": "protection", "filter": {"colours": ["red"]}},
        subtypes=("knight",),
    ),
    rewording("Chromatic Rewording", "red", "blue"),
    rewording("Shifting Map", "swamp", "island"),
    card("instant", "Ember Needle", "{R}", [spell([CREATURE], [damage(2)])]),
    card("instant", "Frost Needle", "{U}", [spell([CREATURE], [damage(2)])]),
]

TEXT_SCENARIOS = [
    scenario(
        "text-change-of-a-colour-word",
        ["612.1", "613.1c", "702.16"],
        "An effect changes the word red to blue in a creature's text, so its "
        "protection from red becomes protection from blue. A red spell may now target "
        "it and a blue spell may not. The creature's own colour is not a word of its "
        "text and stays white.",
        [
            seat(["Crimson Ward Knight", "Island"], ["Chromatic Rewording"]),
            seat(["Mountain", "Island"], ["Ember Needle", "Frost Needle"]),
        ],
        [
            expect(
                can=[may(1, cast="Frost Needle")], cannot=[may(1, cast="Ember Needle")]
            ),
            cast(0, "Chromatic Rewording", target("Crimson Ward Knight")),
            resolve(),
            expect(
                can=[may(1, cast="Ember Needle")],
                cannot=[may(1, cast="Frost Needle")],
                battlefield=[{"name": "Crimson Ward Knight", "colours": ["white"]}],
            ),
            cast(1, "Ember Needle"),
            resolve(),
            expect(battlefield=[{"name": "Crimson Ward Knight", "damage": 2}]),
        ],
    ),
    scenario(
        "text-change-of-a-land-type",
        ["612.1", "613.1c", "613.1d", "702.14"],
        "A land makes every land a Swamp. An effect that begins later changes the word "
        "Swamp to Island in that land's text. Text changes apply in an earlier layer "
        "than type changes whatever their age, so every land becomes an Island and "
        "none a Swamp, and a creature with swampwalk can be blocked by the opponent "
        "who controls those lands.",
        [
            seat(["Swampwalk Adept", "Island"], ["Shifting Map"]),
            seat(["Urborg, Tomb of Yawgmoth", "Forest", "Grizzly Bears"]),
        ],
        [
            expect(
                battlefield=[{"name": "Forest", "subtypes": ["forest", "swamp"]}],
                cannot_block=[
                    {"creature": "Grizzly Bears", "blocks": "Swampwalk Adept"}
                ],
            ),
            cast(0, "Shifting Map", target("Urborg, Tomb of Yawgmoth")),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Forest", "subtypes": ["forest", "island"]},
                    {"name": "Urborg, Tomb of Yawgmoth", "subtypes": ["island"]},
                    {"name": "Island", "subtypes": ["island"]},
                ],
                can_block=[{"creature": "Grizzly Bears", "blocks": "Swampwalk Adept"}],
            ),
        ],
    ),
]

COPIES = [
    creature(
        "Mirror Adept",
        "{3}{U}",
        0,
        0,
        replacement(
            THIS_ENTERS,
            {
                "copy_of": {
                    "filter": {"types": ["creature"]},
                    "except": [{"gain": [kw("flying")]}],
                }
            },
        ),
        subtypes=("shapeshifter",),
    ),
    card(
        "sorcery",
        "Reflection Rite",
        "{1}{U}",
        [
            spell(
                [CREATURE],
                [
                    {
                        "copy_tokens": {
                            "of": {"target": 0},
                            "except": [
                                {"add_types": ["artifact"]},
                                {"gain": [kw("haste")]},
                            ],
                        }
                    }
                ],
            )
        ],
    ),
    card(
        "instant",
        "Doubling Refrain",
        "{U}{U}",
        [
            spell(
                [{"objects": {"zone": "stack", "types": ["instant", "sorcery"]}}],
                [{"copy_spell": {"what": {"target": 0}}}],
            )
        ],
    ),
    dict(
        name="Gilded Hatchling",
        type="Artifact Creature — Bird",
        cost="{2}",
        types=["artifact", "creature"],
        subtypes=["bird"],
        power=0,
        toughness=0,
        abilities=[
            replacement(THIS_ENTERS, {"counters": {"kind": "+1/+1", "count": 2}})
        ],
    ),
]

COPY_SCENARIOS = [
    scenario(
        "copy-with-an-exception-copied-again",
        ["707.2", "707.9", "707.9b", "614.1c"],
        "A creature enters as a copy of another, except that it has flying. The "
        "exception is part of what it is a copy of, so a creature that enters as a "
        "copy of the copy has flying too. The creature first copied does not.",
        [seat(["Island"] * 8, ["Mirror Adept", "Clone"]), seat(["Grizzly Bears"])],
        [
            cast(0, "Mirror Adept"),
            resolve(chosen("Grizzly Bears")),
            expect(
                battlefield=[
                    {
                        "name": "Grizzly Bears",
                        "controller": 0,
                        "power": 2,
                        "keywords": ["flying"],
                    },
                    {
                        "name": "Grizzly Bears",
                        "controller": 1,
                        "not_keywords": ["flying"],
                    },
                ],
                absent=["Mirror Adept"],
            ),
            cast(0, "Clone"),
            resolve(chosen("Grizzly Bears (player 0)")),
            expect(
                battlefield=[
                    {
                        "name": "Grizzly Bears",
                        "controller": 0,
                        "count": 2,
                        "keywords": ["flying"],
                    }
                ],
                absent=["Clone"],
            ),
        ],
    ),
    scenario(
        "copiable-values-leave-out-status-and-effects",
        ["707.2", "110.5"],
        "A creature enters as a copy of a tapped 2/2 that has a +1/+1 counter, 1 "
        "damage, and +3/+3 from a spell. None of these is a copiable value: the copy "
        "is an untapped 2/2 with no counter and no damage.",
        [
            seat(["Island"] * 4, ["Clone"]),
            seat(
                [
                    {
                        "card": "Grizzly Bears",
                        "tapped": True,
                        "damage": 1,
                        "counters": {"+1/+1": 1},
                    },
                    "Forest",
                ],
                ["Giant Growth"],
            ),
        ],
        [
            cast(1, "Giant Growth"),
            resolve(),
            cast(0, "Clone"),
            resolve(chosen("Grizzly Bears")),
            expect(
                battlefield=[
                    {
                        "name": "Grizzly Bears",
                        "controller": 0,
                        "power": 2,
                        "toughness": 2,
                        "tapped": False,
                        "damage": 0,
                        "counters": {},
                    },
                    {
                        "name": "Grizzly Bears",
                        "controller": 1,
                        "power": 6,
                        "toughness": 6,
                        "tapped": True,
                        "damage": 1,
                    },
                ]
            ),
        ],
    ),
    scenario(
        "token-copy-with-an-exception",
        ["707.2", "707.9b", "111.1"],
        "A spell creates a token that is a copy of a creature, except that it is an "
        "artifact and has haste. A creature that then enters as a copy of the token is "
        "an artifact with haste as well, but it is not a token, since being a token is "
        "not a copiable value.",
        [seat(["Island"] * 6, ["Reflection Rite", "Clone"]), seat(["Grizzly Bears"])],
        [
            cast(0, "Reflection Rite"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Grizzly Bears",
                        "controller": 0,
                        "token": True,
                        "keywords": ["haste"],
                        "types": ["artifact", "creature"],
                    }
                ],
                can_attack=["Grizzly Bears (player 0)"],
            ),
            cast(0, "Clone"),
            resolve(chosen("Grizzly Bears (player 0)")),
            expect(
                battlefield=[
                    {
                        "name": "Grizzly Bears",
                        "controller": 0,
                        "count": 1,
                        "token": False,
                        "keywords": ["haste"],
                        "types": ["artifact", "creature"],
                    },
                    {
                        "name": "Grizzly Bears",
                        "controller": 0,
                        "count": 1,
                        "token": True,
                    },
                    {
                        "name": "Grizzly Bears",
                        "controller": 1,
                        "count": 1,
                        "types": ["creature"],
                    },
                ]
            ),
        ],
    ),
    scenario(
        "copied-spell-with-a-new-target",
        ["707.10", "704.5e", "603.2"],
        "A spell copies a spell that deals 3 damage to a player, and its controller "
        "chooses a creature as the copy's new target. The copy is not cast, so an "
        "ability that triggers on casting triggers for the two spells cast and not for "
        "the copy. The copy resolves first and kills the creature; it then ceases to "
        "exist and goes to no graveyard.",
        [
            seat(
                ["Mountain", "Island", "Island", "Guttersnipe"],
                ["Lightning Bolt", "Doubling Refrain"],
            ),
            seat(["Grizzly Bears"]),
        ],
        [
            cast(0, "Lightning Bolt", target("player 1")),
            resolve(),
            cast(0, "Doubling Refrain"),
            resolve(),
            expect(life=[20, 16], stack=["Doubling Refrain", "Lightning Bolt"]),
            resolve("yes", target("Grizzly Bears")),
            expect(stack=["Lightning Bolt", "Lightning Bolt"], graveyard=[1, 0]),
            resolve(),
            expect(absent=["Grizzly Bears"], life=[20, 16]),
            resolve(),
            expect(life=[20, 13], stack=[], graveyard=[2, 1]),
        ],
    ),
    scenario(
        "copy-enters-with-what-it-copies-enters-with",
        ["614.1c", "614.12", "707.2"],
        "A creature that enters as a copy of a 0/0 that enters with two +1/+1 counters "
        "enters with two counters too: what applies to a permanent as it enters is "
        "judged by the permanent as it will be once it has entered, copy effect "
        "included.",
        [
            seat(["Island"] * 4, ["Clone"]),
            seat([{"card": "Gilded Hatchling", "counters": {"+1/+1": 2}}]),
        ],
        [
            cast(0, "Clone"),
            resolve(chosen("Gilded Hatchling")),
            expect(
                battlefield=[
                    {
                        "name": "Gilded Hatchling",
                        "controller": 0,
                        "power": 2,
                        "toughness": 2,
                        "counters": {"+1/+1": 2},
                    }
                ],
                absent=["Clone"],
            ),
        ],
    ),
]

ORDERED = [
    card("artifact", "Morning Bell", "{1}", [triggered(EACH_UPKEEP, gain(1))]),
    card("artifact", "Morning Gong", "{1}", [triggered(EACH_UPKEEP, gain(2))]),
    card(
        "artifact",
        "Rival's Horn",
        "{1}",
        [triggered(EACH_UPKEEP, {"lose_life": {"who": "opponents", "amount": 1}})],
    ),
]

ORDER_SCENARIOS = [
    scenario(
        "triggers-active-player-first",
        ["603.3b"],
        "Three abilities trigger as an upkeep begins, two of the active player's and "
        "one of the other player's. The active player puts theirs on the stack first, "
        "in the order they choose, and the other player's goes on above them, so it "
        "resolves first.",
        [seat(["Morning Bell", "Morning Gong"]), seat(["Rival's Horn"])],
        [
            {"begin": {"step": "upkeep", "choose": [order("Morning Gong")]}},
            expect(
                stack=[
                    "ability of Rival's Horn",
                    "ability of Morning Bell",
                    "ability of Morning Gong",
                ]
            ),
            resolve(),
            expect(life=[19, 20]),
            resolve(times=2),
            expect(life=[22, 20], stack=[]),
        ],
    ),
    scenario(
        "triggers-active-player-first-other-turn",
        ["603.3b"],
        "The same abilities trigger in the other player's upkeep. That player is now "
        "active, so their ability goes on the stack first and resolves last; the other "
        "player orders their own two above it.",
        [seat(["Morning Bell", "Morning Gong"]), seat(["Rival's Horn"])],
        [
            {"begin": {"step": "upkeep", "choose": [order("Morning Bell")]}},
            expect(
                stack=[
                    "ability of Morning Gong",
                    "ability of Morning Bell",
                    "ability of Rival's Horn",
                ]
            ),
            resolve(times=2),
            expect(life=[23, 20]),
            resolve(),
            expect(life=[22, 20], stack=[]),
        ],
        active=1,
    ),
]

DELAYED = [
    card(
        "sorcery",
        "Lingering Hex",
        "{1}{B}",
        [
            spell(
                [PLAYER],
                [
                    {
                        "delayed": {
                            "when": {"begins": {"step": "end"}},
                            "effects": [
                                {"lose_life": {"who": {"target": 0}, "amount": 3}}
                            ],
                        }
                    }
                ],
            )
        ],
    ),
    card(
        "instant",
        "Vengeful Pact",
        "{B}",
        [
            spell(
                [CREATURE],
                [
                    {
                        "delayed": {
                            "when": {
                                "moves": {
                                    "what": {"target": 0},
                                    "from": "battlefield",
                                    "to": "graveyard",
                                }
                            },
                            "effects": [{"draw": {"count": 2}}],
                            "this_turn": True,
                        }
                    }
                ],
            )
        ],
    ),
    enchantment(
        "Verdant Bloom",
        "{G}",
        [
            {"kind": "enchant", "target": {"objects": {"types": ["land"]}}},
            triggered(
                {"tapped_for_mana": {"what": "attached"}}, {"add_mana": {"mana": "{G}"}}
            ),
        ],
        subtypes=["aura"],
    ),
]

DELAYED_SCENARIOS = [
    scenario(
        "delayed-trigger-at-the-next-end-step",
        ["603.7", "603.7a", "603.7b"],
        "A spell makes an ability that triggers at the beginning of the next end step. "
        "It does nothing as the spell resolves, triggers once when the end step "
        "begins, and remembers the player the spell targeted. At the end step of a "
        "later turn it does not trigger again.",
        [seat(["Swamp", "Swamp"], ["Lingering Hex"]), seat()],
        [
            cast(0, "Lingering Hex", target("player 1")),
            resolve(),
            expect(life=[20, 20], stack=[]),
            {"begin": {"step": "upkeep"}},
            expect(stack=[]),
            {"begin": {"step": "end"}},
            expect(stack=["ability of Lingering Hex"]),
            resolve(),
            expect(life=[20, 17]),
            end_turn(),
            {"begin": {"step": "end"}},
            expect(stack=[], life=[20, 17]),
        ],
    ),
    scenario(
        "delayed-trigger-forgotten-at-end-of-turn",
        ["603.7", "603.7b", "603.10a"],
        "A spell makes an ability that triggers when a creature dies this turn. When "
        "that creature dies the same turn, its controller draws two cards. A second "
        "such ability, for another creature, is forgotten when the turn ends, so that "
        "creature dying in the next turn draws nothing.",
        [
            seat(
                ["Swamp", "Swamp", "Mountain", "Mountain"],
                ["Vengeful Pact", "Vengeful Pact", "Lightning Bolt", "Lightning Bolt"],
                library=["Forest", "Forest", "Forest"],
            ),
            seat(["Grizzly Bears", "Raging Goblin"]),
        ],
        [
            cast(0, "Vengeful Pact", target("Raging Goblin")),
            resolve(),
            cast(0, "Vengeful Pact", target("Grizzly Bears")),
            resolve(),
            cast(0, "Lightning Bolt", target("Raging Goblin")),
            resolve(),
            expect(stack=["ability of Vengeful Pact"], hand=[1, 0]),
            resolve(),
            expect(hand=[3, 0]),
            end_turn(),
            cast(0, "Lightning Bolt", target("Grizzly Bears")),
            resolve(),
            expect(absent=["Grizzly Bears"], stack=[], hand=[2, 0]),
        ],
    ),
    scenario(
        "triggered-mana-ability",
        ["605.1b", "605.4a", "605.3b"],
        "An Aura's ability adds one more green mana whenever the land it enchants is "
        "tapped for mana. It is a mana ability, so it resolves at once without using "
        "the stack: the land makes two mana and a spell that costs two is cast with "
        "it.",
        [
            seat(
                ["Forest", {"card": "Verdant Bloom", "attached_to": "Forest"}],
                ["Grizzly Bears"],
            ),
            seat(),
        ],
        [
            activate(0, "Forest"),
            expect(
                pool=[2, 0], stack=[], battlefield=[{"name": "Forest", "tapped": True}]
            ),
            cast(0, "Grizzly Bears"),
            expect(pool=[0, 0], stack=["Grizzly Bears"]),
        ],
    ),
]


def prevent(name, cost, amount=None, targets=ANY_TARGET):
    """Write an instant that prevents damage to its target this turn.

    It prevents the next `amount` of damage, or all of it.
    """
    found = {"to": {"target": 0}}
    if amount:
        found["amount"] = amount
    return card("instant", name, cost, [spell([targets], [{"prevent": found}])])


def destroy(name, **more):
    """Write an instant that destroys a target creature."""
    return card(
        "instant",
        name,
        "{1}{B}",
        [spell([CREATURE], [{"destroy": {"what": {"target": 0}, **more}}])],
    )


YOUR_DRAWS = {"draw": {"who": "you"}}

REPLACEMENTS = [
    prevent("Mending Salve", "{W}", 4),
    prevent("Small Mending", "{W}", 2),
    prevent("Sheltering Fog", "{G}", targets=CREATURE),
    enchantment(
        "Bountiful Nest",
        "{2}{G}",
        [replacement({"tokens": {"controller": "you"}}, {"plus": 1})],
    ),
    dict(
        name="Sluggish Gate",
        type="Land",
        types=["land"],
        abilities=[
            replacement(THIS_ENTERS, "tapped"),
            ability({"tap": True}, [{"add_mana": {"mana": "{C}"}}]),
        ],
    ),
    enchantment(
        "Final Rest",
        "{1}{W}",
        [
            replacement(
                {"move": {"what": {"each": {}}, "to": "graveyard"}}, {"zone": "exile"}
            )
        ],
    ),
    creature(
        "Warden of Growth",
        "{1}{G}",
        2,
        2,
        replacement(
            {
                "move": {
                    "what": {"each": {**YOUR_CREATURES["each"], "other": True}},
                    "to": "battlefield",
                }
            },
            {"counters": {"kind": "+1/+1", "count": 1}},
        ),
        subtypes=("druid",),
    ),
    enchantment(
        "Scholar's Bargain", "{1}{U}", [replacement(YOUR_DRAWS, {"effects": [gain(3)]})]
    ),
    enchantment(
        "Twofold Study",
        "{2}{U}",
        [replacement(YOUR_DRAWS, {"effects": [{"draw": {"count": 2}}]})],
    ),
    card(
        "artifact",
        "Doubling Chalice",
        "{2}",
        [replacement({"gain_life": {"who": "you"}}, {"times": 2})],
    ),
    card(
        "artifact",
        "Thickening Scales",
        "{G}",
        [
            replacement(
                {"counters": {"on": YOUR_CREATURES, "counter": "+1/+1"}}, {"plus": 1}
            )
        ],
    ),
    card(
        "sorcery",
        "Small Blessing",
        "{G}",
        [
            spell(
                [CREATURE],
                [{"put_counters": {"what": {"target": 0}, "counter": "+1/+1"}}],
            )
        ],
    ),
    card(
        "instant",
        "Knit Flesh",
        "{G}",
        [spell([CREATURE], [{"regenerate": {"what": {"target": 0}}}])],
    ),
    destroy("Plain Ruin"),
    destroy("Final Ruin", no_regeneration=True),
    dict(
        name="Rusted Colossus",
        type="Artifact Creature — Golem",
        cost="{4}",
        types=["artifact", "creature"],
        subtypes=["golem"],
        power=4,
        toughness=4,
        abilities=[replacement({"untap": {"what": "this"}}, "nothing")],
    ),
    enchantment(
        "Sealed Archive",
        "{1}{U}",
        [replacement({"begin": {"step": "draw", "whose": "you"}}, "nothing")],
    ),
]

REPLACEMENT_SCENARIOS = [
    scenario(
        "prevent-the-next-damage",
        ["615.1"],
        "An effect prevents the next 4 damage that would be dealt to a player this "
        "turn. It prevents all 3 of the first spell's damage and is left with 1, which "
        "it spends on the second spell's: the player loses 2 life.",
        [
            seat(["Plains"], ["Mending Salve"]),
            seat(["Mountain"] * 2, ["Lightning Bolt"] * 2),
        ],
        [
            cast(0, "Mending Salve", target("player 0")),
            resolve(),
            cast(1, "Lightning Bolt", target("player 0")),
            resolve(),
            expect(life=[20, 20]),
            cast(1, "Lightning Bolt", target("player 0")),
            resolve(),
            expect(life=[18, 20]),
        ],
    ),
    scenario(
        "prevent-all-damage-this-turn",
        ["615.1", "514.2"],
        "An effect prevents all damage that would be dealt to a creature this turn, "
        "however many times. It ends in the cleanup step, and the creature is then "
        "destroyed by 3 damage.",
        [
            seat(["Forest", "Grizzly Bears"], ["Sheltering Fog"]),
            seat(["Mountain"] * 3, ["Lightning Bolt"] * 3),
        ],
        [
            cast(0, "Sheltering Fog"),
            resolve(),
            cast(1, "Lightning Bolt", target("Grizzly Bears")),
            resolve(),
            cast(1, "Lightning Bolt", target("Grizzly Bears")),
            resolve(),
            expect(battlefield=[{"name": "Grizzly Bears", "damage": 0}]),
            end_turn(),
            cast(1, "Lightning Bolt", target("Grizzly Bears")),
            resolve(),
            expect(absent=["Grizzly Bears"]),
        ],
    ),
    scenario(
        "doubler-and-preventer-ordered",
        ["616.1", "615.1"],
        "One effect doubles damage and a shield prevents the next 2 damage to a "
        "player. The player chooses the order. Preventing first, 3 damage becomes 1 "
        "and then 2; doubling first, it becomes 6 and then 4.",
        [
            seat(["Plains", "Plains"], ["Small Mending", "Small Mending"]),
            seat(
                ["Mountain", "Mountain", "Furnace of Rath"],
                ["Lightning Bolt", "Lightning Bolt"],
            ),
        ],
        [
            cast(0, "Small Mending", target("player 0")),
            resolve(),
            cast(1, "Lightning Bolt", target("player 0")),
            resolve(chosen("Small Mending")),
            expect(life=[18, 20]),
            cast(0, "Small Mending", target("player 0")),
            resolve(),
            cast(1, "Lightning Bolt", target("player 0")),
            resolve(chosen("Furnace of Rath")),
            expect(life=[14, 20]),
        ],
    ),
    scenario(
        "token-creation-replaced",
        ["614.1a", "111.1"],
        "An effect makes its controller create one more token whenever that player "
        "would create tokens. A spell that creates two creates three; the same spell "
        "cast by the opponent creates two.",
        [
            seat(["Plains", "Plains", "Bountiful Nest"], ["Raise the Alarm"]),
            seat(["Plains", "Plains"], ["Raise the Alarm"]),
        ],
        [
            cast(0, "Raise the Alarm"),
            resolve(),
            cast(1, "Raise the Alarm"),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Soldier", "controller": 0, "count": 3},
                    {"name": "Soldier", "controller": 1, "count": 2},
                ]
            ),
        ],
    ),
    scenario(
        "enters-tapped",
        ["614.1c", "614.12"],
        "A land that enters tapped is tapped as it is put onto the battlefield, so it "
        "cannot be tapped for mana that turn.",
        [seat(hand=["Sluggish Gate"]), seat()],
        [
            play(0, "Sluggish Gate"),
            expect(
                battlefield=[{"name": "Sluggish Gate", "tapped": True}],
                cannot=[may(0, activate="Sluggish Gate")],
            ),
        ],
    ),
    scenario(
        "exile-instead-of-graveyard",
        ["614.1a", "614.6"],
        "An effect exiles every card that would be put into a graveyard. A creature "
        "dealt lethal damage and the spell that dealt it both go to exile, and no "
        "graveyard gets a card.",
        [seat(["Final Rest", "Grizzly Bears"]), seat(["Mountain"], ["Lightning Bolt"])],
        [
            cast(1, "Lightning Bolt", target("Grizzly Bears")),
            resolve(),
            expect(
                absent=["Grizzly Bears"],
                graveyard=[0, 0],
                zones=[held("Grizzly Bears", "exile"), held("Lightning Bolt", "exile")],
            ),
        ],
    ),
    scenario(
        "enters-with-a-counter-token",
        ["614.1c", "614.12", "122.6"],
        "Each other creature its controller controls enters with an additional +1/+1 "
        "counter. Tokens enter the battlefield too, so two 1/1 tokens enter as 2/2s "
        "with a counter each, as does a creature cast from hand. The creature with the "
        "ability gets none.",
        [
            seat(
                ["Warden of Growth", "Plains", "Plains", "Forest", "Forest"],
                ["Raise the Alarm", "Grizzly Bears"],
            ),
            seat(),
        ],
        [
            cast(0, "Raise the Alarm"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Soldier",
                        "count": 2,
                        "power": 2,
                        "toughness": 2,
                        "token": True,
                        "counters": {"+1/+1": 1},
                    }
                ]
            ),
            cast(0, "Grizzly Bears"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Grizzly Bears",
                        "power": 3,
                        "toughness": 3,
                        "counters": {"+1/+1": 1},
                    },
                    {"name": "Warden of Growth", "power": 2, "counters": {}},
                ]
            ),
        ],
    ),
    scenario(
        "draw-replaced-from-an-empty-library",
        ["614.1a", "614.11", "704.5b"],
        "An effect has its controller gain 3 life in place of each card the player "
        "would draw. It applies even with no card in the library, so the player in the "
        "draw step gains 3 life and has not drawn from an empty library.",
        [seat(["Scholar's Bargain"]), seat()],
        [
            {"begin": {"step": "draw"}},
            expect(life=[23, 20], hand=[0, 0], lost=[False, False]),
        ],
    ),
    scenario(
        "replacement-applies-once",
        ["614.5"],
        "An effect has its controller draw two cards in place of each card the player "
        "would draw. The two draws that replace the first are not replaced again, so "
        "the player draws two cards and not more.",
        [
            seat(["Twofold Study"], library=["Forest", "Forest", "Forest", "Forest"]),
            seat(),
        ],
        [
            {"begin": {"step": "draw"}},
            expect(hand=[2, 0], library=[2, 0]),
        ],
    ),
    scenario(
        "life-gain-replaced",
        ["614.1a", "614.5"],
        "An effect doubles the life its controller would gain, and a second does the "
        "same. Each applies once, so 3 life becomes 12. The opponent's gain is not "
        "doubled.",
        [
            seat(["Doubling Chalice", "Doubling Chalice", "Plains"], ["Pale Verdict"]),
            seat(["Plains"], ["Pale Verdict"]),
        ],
        [
            cast(0, "Pale Verdict"),
            resolve(chosen("Doubling Chalice")),
            expect(life=[32, 20]),
            cast(1, "Pale Verdict"),
            resolve(),
            expect(life=[32, 23]),
        ],
    ),
    scenario(
        "counters-replaced",
        ["614.1a", "122.6"],
        "An effect puts one more +1/+1 counter on its controller's creatures whenever "
        "such counters would be put on them. A spell that puts one puts two. A "
        "creature that enters with two counters is given them as it enters, which "
        "counts as putting them, so it enters with three.",
        [
            seat(
                ["Thickening Scales", "Grizzly Bears", "Forest", "Forest", "Forest"],
                ["Small Blessing", "Gilded Hatchling"],
            ),
            seat(),
        ],
        [
            cast(0, "Small Blessing"),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Grizzly Bears", "power": 4, "counters": {"+1/+1": 2}}
                ]
            ),
            cast(0, "Gilded Hatchling"),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Gilded Hatchling", "power": 3, "counters": {"+1/+1": 3}}
                ]
            ),
        ],
    ),
    scenario(
        "regeneration-shield",
        ["701.19", "614.8", "704.5g"],
        "A creature with a regeneration shield is dealt lethal damage. In place of "
        "being destroyed it is tapped and its damage is removed. The shield is then "
        "used up, so the next effect that destroys the creature does.",
        [
            seat(["Grizzly Bears", "Forest"], ["Knit Flesh"]),
            seat(["Mountain", "Swamp", "Swamp"], ["Lightning Bolt", "Plain Ruin"]),
        ],
        [
            cast(0, "Knit Flesh"),
            resolve(),
            cast(1, "Lightning Bolt", target("Grizzly Bears")),
            resolve(),
            expect(
                battlefield=[{"name": "Grizzly Bears", "tapped": True, "damage": 0}]
            ),
            cast(1, "Plain Ruin"),
            resolve(),
            expect(
                absent=["Grizzly Bears"], zones=[held("Grizzly Bears", "graveyard")]
            ),
        ],
    ),
    scenario(
        "destroy-that-cannot-be-regenerated",
        ["701.19", "614.8"],
        "An effect that destroys a creature and says it cannot be regenerated destroys "
        "it in spite of its regeneration shield.",
        [
            seat(["Grizzly Bears", "Forest"], ["Knit Flesh"]),
            seat(["Swamp", "Swamp"], ["Final Ruin"]),
        ],
        [
            cast(0, "Knit Flesh"),
            resolve(),
            cast(1, "Final Ruin"),
            resolve(),
            expect(absent=["Grizzly Bears"]),
        ],
    ),
    scenario(
        "untap-replaced",
        ["502.3"],
        "A permanent that does not untap during its controller's untap step stays "
        "tapped while every other permanent of that player untaps.",
        [
            seat(
                [
                    {"card": "Rusted Colossus", "tapped": True},
                    {"card": "Forest", "tapped": True},
                ]
            ),
            seat(),
        ],
        [
            {"begin": {"step": "untap"}},
            expect(
                battlefield=[
                    {"name": "Rusted Colossus", "tapped": True},
                    {"name": "Forest", "tapped": False},
                ]
            ),
        ],
    ),
    scenario(
        "step-skipped",
        ["614.1b", "614.10"],
        "A player who skips their draw step does not draw in it.",
        [seat(["Sealed Archive"], library=["Forest"]), seat()],
        [
            {"begin": {"step": "draw"}},
            expect(hand=[0, 0], library=[1, 0]),
        ],
    ),
]

LINKED = [
    card(
        "artifact",
        "Twin Vault",
        "{3}",
        [
            ability(
                {"mana": "{1}"},
                [{"exile": {"what": {"target": 0}, "link": "left"}}],
                [CREATURE],
            ),
            ability(
                {"mana": "{1}"},
                [{"exile": {"what": {"target": 0}, "link": "right"}}],
                [{"objects": {"types": ["artifact"], "other": True}}],
            ),
            ability(
                {"mana": "{2}"},
                [{"return": {"what": {"linked": "left"}, "to": "battlefield"}}],
            ),
        ],
    ),
]

LINKED_SCENARIOS = [
    scenario(
        "two-links-kept-apart",
        ["607.1", "607.2a"],
        "One object has two abilities that exile cards, each linked to a different "
        "ability, and a third that returns the cards the first exiled. It returns the "
        "creature the first exiled and leaves the artifact the second exiled in exile.",
        [seat(["Twin Vault"] + ["Mountain"] * 4), seat(["Grizzly Bears", "Ember Rod"])],
        [
            activate(0, "Twin Vault"),
            resolve(),
            activate(0, "Twin Vault"),
            resolve(),
            expect(zones=[held("Grizzly Bears", "exile"), held("Ember Rod", "exile")]),
            activate(0, "Twin Vault"),
            resolve(),
            expect(
                battlefield=[{"name": "Grizzly Bears", "controller": 1}],
                zones=[held("Ember Rod", "exile")],
            ),
        ],
    ),
]

MODAL = [
    modal(
        "Tri-Edge Charm",
        "{R}",
        1,
        1,
        [
            ([CREATURE], [damage(2)]),
            ([], [gain(3)]),
            ([PLAYER], [{"lose_life": {"who": {"target": 0}, "amount": 1}}]),
        ],
    ),
    modal(
        "Twin Command",
        "{1}{R}",
        2,
        2,
        [
            ([PLAYER], [damage(2)]),
            ([], [gain(2)]),
            (
                [{"objects": {"types": ["artifact"]}}],
                [{"destroy": {"what": {"target": 0}}}],
            ),
        ],
        kind="sorcery",
    ),
]

MODAL_SCENARIOS = [
    scenario(
        "modal-choose-one",
        ["700.2", "601.2b", "601.2c"],
        "A spell with three modes is cast twice. Cast with its second mode it asks for "
        "no target and its controller gains 3 life; cast with its first mode it "
        "targets a creature and deals 2 damage to it. The modes not chosen do nothing.",
        [
            seat(["Mountain", "Mountain"], ["Tri-Edge Charm", "Tri-Edge Charm"]),
            seat(["Grizzly Bears"]),
        ],
        [
            cast(0, "Tri-Edge Charm", mode(1)),
            expect(stack=["Tri-Edge Charm"]),
            resolve(),
            expect(life=[23, 20], battlefield=[{"name": "Grizzly Bears", "damage": 0}]),
            cast(0, "Tri-Edge Charm", mode(0)),
            resolve(),
            expect(life=[23, 20], absent=["Grizzly Bears"]),
        ],
    ),
    scenario(
        "modal-choose-two",
        ["700.2", "601.2b", "601.2c"],
        "A spell's controller chooses two different modes, each with its own target: 2 "
        "damage to a player and destroying an artifact. The mode that gains life is "
        "not chosen.",
        [seat(["Mountain", "Mountain"], ["Twin Command"]), seat(["Ember Rod"])],
        [
            cast(0, "Twin Command", mode(2), mode(0), target("player 1")),
            resolve(),
            expect(
                life=[20, 18],
                absent=["Ember Rod"],
                zones=[held("Ember Rod", "graveyard")],
            ),
        ],
    ),
]

TOGETHER = [
    creature(
        "Mourning Witness",
        "{1}{W}",
        1,
        3,
        triggered(
            {
                "moves": {
                    "what": {"each": {"types": ["creature"], "other": True}},
                    "from": "battlefield",
                    "to": "graveyard",
                }
            },
            gain(1),
        ),
        subtypes=("cleric",),
    ),
    creature(
        "Greeting Witness",
        "{1}{W}",
        1,
        3,
        triggered(
            {
                "moves": {
                    "what": {"each": {"types": ["creature"], "other": True}},
                    "to": "battlefield",
                }
            },
            gain(1),
        ),
        subtypes=("cleric",),
    ),
    card(
        "sorcery",
        "Total Ruin",
        "{2}{W}",
        [spell([], [{"destroy": {"what": {"each": {"types": ["creature"]}}}}])],
    ),
    card(
        "sorcery",
        "Mass Return",
        "{2}{B}",
        [
            spell(
                [],
                [
                    {
                        "return": {
                            "what": {
                                "each": {
                                    "zone": "graveyard",
                                    "types": ["creature"],
                                    "owner": "you",
                                }
                            },
                            "to": "battlefield",
                        }
                    }
                ],
            )
        ],
    ),
]

TOGETHER_SCENARIOS = [
    scenario(
        "destroyed-together-see-each-other-leave",
        ["603.10a", "603.6c"],
        "Two creatures that each trigger when another creature dies are destroyed at "
        "the same time as a third creature. Each looks back at the game as it was "
        "before they left, so each sees the other two die: four abilities trigger.",
        [
            seat(
                ["Plains", "Plains", "Plains", "Mourning Witness", "Mourning Witness"],
                ["Total Ruin"],
            ),
            seat(["Grizzly Bears"]),
        ],
        [
            cast(0, "Total Ruin"),
            resolve(),
            expect(
                absent=["Mourning Witness", "Grizzly Bears"],
                stack=["ability of Mourning Witness"] * 4,
            ),
            resolve(times=4),
            expect(life=[24, 20]),
        ],
    ),
    scenario(
        "entering-together-see-each-other-enter",
        ["603.6a", "603.2"],
        "Two creatures that each trigger when another creature enters return to the "
        "battlefield at the same time as a third creature. Every permanent on the "
        "battlefield after the event, the newcomers included, is checked, so each sees "
        "the other two enter: four abilities trigger.",
        [
            seat(
                ["Swamp", "Swamp", "Swamp"],
                ["Mass Return"],
                graveyard=["Greeting Witness", "Greeting Witness", "Grizzly Bears"],
            ),
            seat(),
        ],
        [
            cast(0, "Mass Return"),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Greeting Witness", "count": 2},
                    {"name": "Grizzly Bears"},
                ],
                stack=["ability of Greeting Witness"] * 4,
            ),
            resolve(times=4),
            expect(life=[24, 20]),
        ],
    ),
]

BOUNDS = [
    enchantment(
        "Echoing Spring", "{1}{W}", [triggered({"gains_life": {"who": "you"}}, gain(1))]
    ),
]

BOUND_SCENARIOS = [
    scenario(
        "mandatory-loop-is-a-draw",
        ["104.4b", "733.4"],
        "An ability that gains life whenever its controller gains life starts a loop "
        "no player can stop once an ability at the beginning of the upkeep gains life. "
        "The game cannot go on and is a draw, and neither player has lost.",
        [seat(["Morning Bell", "Echoing Spring"]), seat()],
        [
            {"turns": {"count": 1}},
            expect(drawn=True, lost=[False, False]),
        ],
    ),
    scenario(
        "largest-x-offered",
        ["107.3", "601.2b"],
        "No rule bounds X, but the engine offers values of X only up to 30. A player "
        "with 36 mana who takes the largest value offered casts a spell that costs "
        "{X}{R} for 31 mana, keeps 5, and deals 30 damage.",
        [seat(["Island"], ["Scaling Blast"], mana="{C}" * 35 + "{R}"), seat()],
        [
            cast(0, "Scaling Blast", {"place": 0}, target("player 1")),
            expect(pool=[5, 0], stack=["Scaling Blast"]),
            resolve(),
            expect(life=[20, -10], lost=[False, True]),
        ],
    ),
]

MORE = [
    card(
        "instant",
        "Erasing Ruin",
        "{1}{B}",
        [
            spell(
                [CREATURE],
                [
                    {
                        "replacing": {
                            "replacement": {
                                "event": {
                                    "move": {"what": {"target": 0}, "to": "graveyard"}
                                },
                                "with": {"zone": "exile"},
                            },
                            "effects": [{"destroy": {"what": {"target": 0}}}],
                        }
                    }
                ],
            )
        ],
    ),
    enchantment(
        "Homeward Ward",
        "{2}{U}",
        [
            replacement(
                {
                    "move": {
                        "what": {"each": {"types": ["creature"]}},
                        "from": "battlefield",
                        "to": "graveyard",
                    }
                },
                {"zone": "hand"},
            )
        ],
    ),
    enchantment(
        "Verdant Echo",
        "{1}{G}",
        [
            triggered(
                {
                    "tapped_for_mana": {
                        "what": {"each": {"subtypes": ["forest"], "controller": "you"}}
                    }
                },
                {"add_mana": {"mana": "{G}"}},
            )
        ],
    ),
    creature("Echo Colossus", "{3}{G}", 4, 4, subtypes=("giant",)),
    card(
        "sorcery",
        "Emblem Lesson",
        "{1}{W}",
        [
            spell(
                [],
                [
                    {
                        "emblem": {
                            "abilities": [
                                static(
                                    {"continuous": pump_each(1, 1)},
                                    zone="command",
                                ),
                                triggered(
                                    {"begins": {"step": "upkeep", "whose": "you"}},
                                    {"gain_life": {"amount": 1}},
                                    zone="command",
                                ),
                            ]
                        }
                    }
                ],
            )
        ],
    ),
    card(
        "sorcery",
        "Crowning Lesson",
        "{1}{W}",
        [spell([], [{"designate": {"name": "monarch"}}])],
    ),
]

MORE_SCENARIOS = [
    scenario(
        "self-replacement-first",
        ["614.15", "614.6", "616.1"],
        "A spell's own replacement of what it does applies before any other "
        "replacement effect. A creature destroyed by a spell that exiles it instead is "
        "exiled, though another effect would return a creature put into a graveyard to "
        "its owner's hand; destroyed by another spell, it is returned.",
        [
            seat(
                ["Swamp", "Swamp", "Swamp", "Swamp"], ["Destroy Lesson", "Erasing Ruin"]
            ),
            seat(["Homeward Ward", "Grizzly Bears", "Raging Goblin"]),
        ],
        [
            cast(0, "Destroy Lesson", target("Grizzly Bears")),
            resolve(),
            expect(zones=[held("Grizzly Bears", "hand")]),
            cast(0, "Erasing Ruin"),
            resolve(),
            expect(
                zones=[held("Raging Goblin", "exile")], graveyard=[2, 0], hand=[0, 1]
            ),
        ],
    ),
    scenario(
        "triggered-mana-counts-toward-casting",
        ["605.1b", "601.2g"],
        "Mana that a triggered mana ability adds as a land is tapped for mana counts "
        "towards what its controller can pay: two Forests, each adding a second {G} as "
        "it is tapped, pay for a spell of four.",
        [seat(["Forest", "Forest", "Verdant Echo"], ["Echo Colossus"]), seat()],
        [
            expect(can=[may(0, cast="Echo Colossus")]),
            cast(0, "Echo Colossus"),
            expect(
                pool=[0, 0],
                battlefield=[{"name": "Forest", "count": 2, "tapped": True}],
            ),
            resolve(),
            expect(battlefield=[{"name": "Echo Colossus", "power": 4}]),
        ],
    ),
    scenario(
        "emblem",
        ["114.1", "114.2", "114.4"],
        "An effect may give a player an emblem: an object in the command zone that is "
        "no card, whose abilities work from there for the rest of the game, unaffected "
        "by what happens on the battlefield.",
        [
            seat(
                ["Plains", "Plains", "Grizzly Bears"],
                ["Emblem Lesson"],
                library=["Plains"],
            ),
            seat(library=["Plains"]),
        ],
        [
            cast(0, "Emblem Lesson"),
            resolve(),
            expect(
                zones=[held("Emblem", "command")],
                battlefield=[{"name": "Grizzly Bears", "power": 3, "toughness": 3}],
                graveyard=[1, 0],
            ),
            turn(1),
            turn(0, until="draw"),
            expect(life=[21, 20]),
        ],
    ),
    scenario(
        "the-monarch",
        ["726.1", "726.2", "726.3"],
        "A player who becomes the monarch draws a card as each of their end steps "
        "begins. When a creature deals combat damage to the monarch, its controller "
        "becomes the monarch, and there is never more than one.",
        [
            seat(
                ["Plains", "Plains"], ["Crowning Lesson"], library=["Plains", "Plains"]
            ),
            seat(["Grizzly Bears"], library=["Forest", "Forest"]),
        ],
        [
            cast(0, "Crowning Lesson"),
            resolve(),
            expect(zones=[held("monarch", "command")]),
            begin("end"),
            resolve(),
            expect(hand=[1, 0]),
            turn(1, attack("Grizzly Bears", "player 0"), until="end"),
            resolve(),
            expect(life=[18, 20], hand=[1, 2], stack=[]),
        ],
    ),
]

CARDS = [
    *COSTS,
    *AMOUNTS,
    *TEXT,
    *COPIES,
    *ORDERED,
    *DELAYED,
    *REPLACEMENTS,
    *LINKED,
    *MODAL,
    *TOGETHER,
    *BOUNDS,
    *MORE,
]

SCENARIOS = [
    *COST_SCENARIOS,
    *AMOUNT_SCENARIOS,
    *TEXT_SCENARIOS,
    *COPY_SCENARIOS,
    *ORDER_SCENARIOS,
    *DELAYED_SCENARIOS,
    *REPLACEMENT_SCENARIOS,
    *LINKED_SCENARIOS,
    *MODAL_SCENARIOS,
    *TOGETHER_SCENARIOS,
    *BOUND_SCENARIOS,
    *MORE_SCENARIOS,
]
