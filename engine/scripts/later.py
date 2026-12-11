"""Keyword abilities and actions of the later sets that the language writes as it is.

Each keyword stands for abilities the Magic crate writes out, as those of `keywords` do.
"""

from casting import burn, mana
from helpers import (
    PLAYER,
    activate,
    attack,
    begin,
    cast,
    chosen,
    expect,
    held,
    instant,
    kw,
    may,
    pair,
    resolve,
    scenario,
    seat,
    sorcery,
    static,
    target,
    triggered,
    turn,
)
from keywords import ENTERS, adept
from permanents import commander

ESCAPES_WITH = static(
    {
        "replacement": {
            "event": {"move": {"what": "this", "to": "battlefield"}},
            "with": {"counters": {"kind": "+1/+1", "count": 1}},
        }
    },
    condition={"cast_with": "escape"},
)
GAINS_ONE = triggered(ENTERS, {"gain_life": {"amount": 1}})
BARGAINED_LOSS = {
    "if": {
        "condition": {"cast_with": "bargain"},
        "then": [{"lose_life": {"who": {"target": 0}, "amount": 4}}],
        "otherwise": [{"lose_life": {"who": {"target": 0}, "amount": 2}}],
    }
}
TIME_TRAVEL = [
    {
        "for_each": {
            "what": {"each": selected},
            "effects": [
                {
                    "one_of": {
                        "options": [
                            [],
                            [{"put_counters": {"what": "it", "counter": "time"}}],
                            [{"remove_counters": {"what": "it", "counter": "time"}}],
                        ]
                    }
                }
            ],
        }
    }
    for selected in [
        {"zone": "exile", "owner": "you", "keywords": ["suspend"], "counter": "time"},
        {"controller": "you", "counter": "time"},
    ]
]


def equipment(name, keyword):
    """Make an Equipment with the keyword that equipped creatures get +1/+1 from."""
    return dict(
        name=name,
        type="Artifact — Equipment",
        cost="{2}",
        types=["artifact"],
        subtypes=["equipment"],
        abilities=[
            kw(keyword),
            static(
                {
                    "continuous": {
                        "affects": "attached",
                        "modify": [{"add_power_toughness": [1, 1]}],
                    }
                }
            ),
            kw("equip", cost=mana("{2}")),
        ],
    )


def equipped_token(equipment_name, keyword, token, power, rule, about):
    """Write the scenario of an Equipment that makes a token and is attached to it."""
    return scenario(
        f"keyword-{keyword.replace(' ', '-').replace('!', '').lower()}",
        [rule, "301.5c"],
        about,
        [seat(["Plains", "Plains"], [equipment_name]), seat()],
        [
            cast(0, equipment_name),
            resolve(),
            expect(stack=[f"ability of {equipment_name}"]),
            resolve(),
            expect(
                stack=[],
                battlefield=[
                    {
                        "name": token,
                        "token": True,
                        "power": power,
                        "toughness": power,
                    },
                    {"name": equipment_name, "attached_to": token},
                ],
            ),
        ],
    )


CARDS = [
    adept("Outlast Adept", "{W}", 1, 1, kw("outlast", cost=mana("{W}"))),
    adept("Renown Adept", "{1}{W}", 2, 2, kw("renown", amount=2)),
    adept(
        "Twice-Renowned Adept",
        "{2}{W}",
        1,
        1,
        kw("double strike"),
        kw("renown", amount=1),
    ),
    adept("Ingest Adept", "{2}", 2, 2, kw("ingest")),
    adept(
        "Fabricate Adept",
        "{2}",
        1,
        1,
        kw("fabricate", amount=2),
        types=["artifact", "creature"],
        type="Artifact Creature — Adept",
    ),
    adept("Mentor Adept", "{2}{W}", 3, 3, kw("mentor")),
    adept("Training Adept", "{W}", 1, 1, kw("training")),
    adept("Decayed Adept", "{B}", 2, 2, kw("decayed")),
    burn("Casualty Lesson", "instant", "{1}{R}", 2, kw("casualty", amount=2)),
    adept("Squad Adept", "{1}{W}", 2, 2, kw("squad", cost=mana("{2}"))),
    sorcery("Bargain Lesson", "{1}{B}", [PLAYER], [BARGAINED_LOSS], kw("bargain")),
    adept(
        "Offspring Adept",
        "{1}{G}",
        3,
        3,
        kw("offspring", cost=mana("{2}")),
        GAINS_ONE,
    ),
    adept(
        "Escape Adept",
        "{1}{R}",
        2,
        2,
        kw(
            "escape",
            cost={
                "mana": "{R}{R}",
                "exile": {"count": 2, "filter": {"zone": "graveyard"}},
            },
        ),
        ESCAPES_WITH,
    ),
    adept("Scavenge Adept", "{1}{G}", 3, 2, kw("scavenge", cost=mana("{2}{G}"))),
    burn("Retrace Lesson", "sorcery", "{1}{R}", 2, kw("retrace")),
    burn("Jump-start Lesson", "instant", "{R}", 1, kw("jump-start")),
    adept(
        "Retrace Dasher",
        "{2}{R}",
        2,
        2,
        kw("retrace"),
        kw("dash", cost=mana("{R}")),
    ),
    adept(
        "Retrace Warper",
        "{2}{R}",
        3,
        3,
        kw("retrace"),
        kw("warp", cost=mana("{R}")),
    ),
    commander(
        "Evoke Commander",
        "{3}{W}",
        3,
        3,
        triggered(ENTERS, {"gain_life": {"amount": 3}}),
        kw("evoke", cost=mana("{W}")),
    ),
    instant(
        "Ossify Lesson",
        "{U}",
        [{"objects": {"types": ["artifact"]}}],
        [
            {
                "continuous": {
                    "affects": {"target": 0},
                    "modify": [{"set_types": ["artifact"]}],
                }
            }
        ],
    ),
    adept("Warp Adept", "{3}{R}", 4, 3, kw("warp", cost=mana("{R}"))),
    sorcery("Time Travel Lesson", "{U}", [], TIME_TRAVEL),
    dict(
        name="Living Metal Hauler",
        type="Artifact — Vehicle",
        cost="{3}",
        types=["artifact"],
        subtypes=["vehicle"],
        power=3,
        toughness=3,
        abilities=[kw("living metal")],
    ),
    adept("Ravenous Adept", "{X}{G}", 0, 0, kw("ravenous")),
    adept("Unearth Adept", "{2}{B}", 3, 2, kw("unearth", cost=mana("{B}"))),
    equipment("Germ Blade", "living weapon"),
    equipment("Rebel Blade", "for mirrodin!"),
    equipment("Hero Blade", "job select"),
    adept(
        "Impending Overseer",
        "{3}{U}{U}",
        5,
        5,
        kw("impending", amount=2, cost=mana("{1}{U}")),
        types=["enchantment", "creature"],
        type="Enchantment Creature — Adept",
    ),
]

SCENARIOS = [
    scenario(
        "keyword-outlast",
        ["702.107a", "602.5d"],
        "Outlast is an activated ability: pay its cost and tap the creature to put a "
        "+1/+1 counter on it, only when its controller could cast a sorcery. While a "
        "spell is on the stack it cannot be activated.",
        [seat(["Outlast Adept", "Plains", "Mountain"], ["Lightning Bolt"]), seat()],
        [
            expect(can=[may(0, activate="Outlast Adept")]),
            cast(0, "Lightning Bolt", target("player 1")),
            expect(cannot=[may(0, activate="Outlast Adept")]),
            resolve(),
            activate(0, "Outlast Adept"),
            expect(
                stack=["ability of Outlast Adept"],
                battlefield=[
                    {"name": "Outlast Adept", "tapped": True},
                    {"name": "Plains", "tapped": True},
                ],
            ),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Outlast Adept",
                        "power": 2,
                        "toughness": 2,
                        "counters": {"+1/+1": 1},
                    }
                ],
                cannot=[may(0, activate="Outlast Adept")],
            ),
        ],
    ),
    scenario(
        "keyword-renown",
        ["702.112a", "603.4"],
        "When a creature with renown deals combat damage to a player, if it is not "
        "renowned, it gets its +1/+1 counters and becomes renowned. A renowned "
        "creature's second hit, here its double strike's regular damage, does not "
        "trigger it again.",
        [seat(["Renown Adept", "Twice-Renowned Adept"]), seat()],
        [
            begin(
                "declare_attackers",
                attack("Renown Adept"),
                attack("Twice-Renowned Adept"),
            ),
            begin("declare_blockers"),
            begin("combat_damage"),
            expect(life=[20, 19], stack=["ability of Twice-Renowned Adept"]),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Twice-Renowned Adept",
                        "power": 2,
                        "counters": {"+1/+1": 1},
                    }
                ]
            ),
            begin("combat_damage"),
            expect(life=[20, 15], stack=["ability of Renown Adept"]),
            resolve(),
            expect(
                stack=[],
                battlefield=[
                    {"name": "Renown Adept", "power": 4, "counters": {"+1/+1": 2}},
                    {
                        "name": "Twice-Renowned Adept",
                        "power": 2,
                        "counters": {"+1/+1": 1},
                    },
                ],
            ),
        ],
    ),
    scenario(
        "keyword-ingest",
        ["702.115a"],
        "When a creature with ingest deals combat damage to a player, that player "
        "exiles the top card of their library.",
        [seat(["Ingest Adept"]), seat(library=["Forest", "Island"])],
        [
            begin("declare_attackers", attack("Ingest Adept")),
            begin("declare_blockers"),
            begin("combat_damage"),
            expect(life=[20, 18], stack=["ability of Ingest Adept"]),
            resolve(),
            expect(
                library=[0, 1],
                zones=[held("Forest", "exile"), held("Island", "library")],
            ),
        ],
    ),
    scenario(
        "keyword-fabricate",
        ["702.123a", "111.10"],
        "When a permanent with fabricate N enters, its controller puts N +1/+1 "
        "counters on it or creates N 1/1 colourless Servo artifact creature tokens.",
        [seat(["Island"] * 4, ["Fabricate Adept", "Fabricate Adept"]), seat()],
        [
            cast(0, "Fabricate Adept"),
            resolve(),
            expect(stack=["ability of Fabricate Adept"]),
            resolve({"number": 0}),
            expect(
                battlefield=[
                    {"name": "Fabricate Adept", "power": 3, "counters": {"+1/+1": 2}}
                ]
            ),
            cast(0, "Fabricate Adept"),
            resolve(),
            resolve({"number": 1}),
            expect(
                battlefield=[
                    {
                        "name": "Servo",
                        "count": 2,
                        "power": 1,
                        "toughness": 1,
                        "types": ["artifact", "creature"],
                        "colours": [],
                        "token": True,
                    },
                    {"name": "Fabricate Adept", "count": 1, "power": 1},
                ]
            ),
        ],
    ),
    scenario(
        "keyword-mentor",
        ["702.134a", "115.1"],
        "Whenever a creature with mentor attacks, its controller puts a +1/+1 counter "
        "on target attacking creature with lesser power. A creature with equal power "
        "cannot be the target.",
        [seat(["Mentor Adept", "Grizzly Bears", "Stout Adept"]), seat()],
        [
            begin(
                "declare_attackers",
                attack("Mentor Adept"),
                attack("Grizzly Bears"),
                attack("Stout Adept"),
            ),
            expect(stack=["ability of Mentor Adept"]),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Grizzly Bears", "power": 3, "counters": {"+1/+1": 1}},
                    {"name": "Stout Adept", "power": 3, "counters": {}},
                ]
            ),
        ],
    ),
    scenario(
        "keyword-mentor-no-target",
        ["702.134a", "603.3d"],
        "With no attacking creature of lesser power, mentor's ability has no target "
        "and is removed from the stack.",
        [seat(["Mentor Adept", "Stout Adept"]), seat()],
        [
            begin("declare_attackers", attack("Mentor Adept"), attack("Stout Adept")),
            expect(stack=[]),
        ],
    ),
    scenario(
        "keyword-training",
        ["702.149a"],
        "A creature with training gets a +1/+1 counter whenever it attacks with "
        "another creature of greater power. Beside a creature of equal power, or "
        "alone, it gets none.",
        [
            seat(
                ["Training Adept", "Grizzly Bears", "Black Adept"], library=["Plains"]
            ),
            seat(library=["Plains"]),
        ],
        [
            begin("declare_attackers", attack("Training Adept"), attack("Black Adept")),
            expect(stack=[]),
            {"end_turn": {}},
            turn(1),
            turn(0, until="precombat_main"),
            begin(
                "declare_attackers", attack("Training Adept"), attack("Grizzly Bears")
            ),
            expect(stack=["ability of Training Adept"]),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Training Adept", "power": 2, "counters": {"+1/+1": 1}}
                ]
            ),
        ],
    ),
    scenario(
        "keyword-training-checked-as-it-triggers",
        ["702.149a", "603.2", "603.4"],
        "Training's other creature of greater power is part of its trigger event, not "
        "an intervening if: it is checked only as the creature attacks, so the counter "
        "is put on though the greater creature has left by the time the ability "
        "resolves.",
        [
            seat(
                ["Training Adept", "Grizzly Bears", "Mountain"],
                ["Lightning Bolt"],
            ),
            seat(),
        ],
        [
            begin(
                "declare_attackers", attack("Training Adept"), attack("Grizzly Bears")
            ),
            expect(stack=["ability of Training Adept"]),
            cast(0, "Lightning Bolt", target("Grizzly Bears")),
            resolve(),
            expect(absent=["Grizzly Bears"], stack=["ability of Training Adept"]),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Training Adept", "power": 2, "counters": {"+1/+1": 1}}
                ]
            ),
        ],
    ),
    scenario(
        "keyword-decayed",
        ["702.147a", "506.4"],
        "A creature with decayed cannot block, and when it attacks it is sacrificed "
        "at the end of combat.",
        [seat(["Decayed Adept"]), seat(["Grizzly Bears"])],
        [
            begin("declare_attackers", attack("Decayed Adept")),
            expect(stack=["ability of Decayed Adept"]),
            resolve(),
            begin("declare_blockers"),
            begin("combat_damage"),
            expect(life=[20, 18], battlefield=[{"name": "Decayed Adept"}]),
            begin("end_of_combat"),
            expect(stack=["ability of Decayed Adept"]),
            resolve(),
            expect(
                absent=["Decayed Adept"],
                zones=[held("Decayed Adept", "graveyard")],
            ),
        ],
    ),
    scenario(
        "keyword-decayed-cannot-block",
        ["702.147a", "509.1b"],
        "A creature with decayed cannot be declared as a blocker.",
        [seat(["Grizzly Bears"]), seat(["Decayed Adept", "Black Adept"])],
        [
            expect(
                cannot_block=[pair("Decayed Adept", "Grizzly Bears")],
                can_block=[pair("Black Adept", "Grizzly Bears")],
            ),
        ],
    ),
    scenario(
        "keyword-casualty",
        ["702.153a", "707.10"],
        "As a spell with casualty N is cast, its controller may sacrifice a creature "
        "with power N or more; when they do, the spell is copied. A creature of less "
        "power cannot be sacrificed for it.",
        [
            seat(
                ["Mountain", "Mountain", "Black Adept", "Grizzly Bears"],
                ["Casualty Lesson"],
            ),
            seat(),
        ],
        [
            cast(0, "Casualty Lesson", "yes", target("player 1")),
            expect(
                stack=["ability of Casualty Lesson", "Casualty Lesson"],
                absent=["Grizzly Bears"],
                battlefield=[{"name": "Black Adept"}],
            ),
            resolve("no"),
            expect(stack=["Casualty Lesson", "Casualty Lesson"]),
            resolve(times=2),
            expect(stack=[], life=[20, 16]),
        ],
    ),
    scenario(
        "keyword-squad",
        ["702.157a"],
        "Squad is an additional cost that may be paid any number of times. When the "
        "creature enters, it makes a token copy of itself for each time it was paid.",
        [seat(["Plains"] * 6, ["Squad Adept"]), seat()],
        [
            cast(0, "Squad Adept", "yes", "yes"),
            expect(battlefield=[{"name": "Plains", "count": 6, "tapped": True}]),
            resolve(),
            expect(stack=["ability of Squad Adept"]),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Squad Adept", "count": 2, "token": True, "power": 2},
                    {"name": "Squad Adept", "count": 1, "token": False},
                ]
            ),
        ],
    ),
    scenario(
        "keyword-squad-unpaid",
        ["702.157a", "603.4"],
        "A creature with squad cast without its squad cost paid makes no copies.",
        [seat(["Plains"] * 2, ["Squad Adept"]), seat()],
        [
            cast(0, "Squad Adept"),
            resolve(),
            expect(stack=[], battlefield=[{"name": "Squad Adept", "count": 1}]),
        ],
    ),
    scenario(
        "keyword-bargain",
        ["702.166a", "702.166b"],
        "Bargain is an additional cost: sacrifice an artifact, an enchantment, or a "
        "token. A spell that was bargained does what it says for a bargained spell. A "
        "creature that is neither cannot be sacrificed for it.",
        [
            seat(
                ["Swamp", "Swamp", "Swamp", "Swamp", "Grizzly Bears", "Tester Relic"],
                ["Bargain Lesson", "Bargain Lesson"],
            ),
            seat(),
        ],
        [
            cast(0, "Bargain Lesson", "yes", target("player 1")),
            expect(absent=["Tester Relic"], battlefield=[{"name": "Grizzly Bears"}]),
            resolve(),
            expect(life=[20, 16]),
            cast(0, "Bargain Lesson", "no", target("player 1")),
            resolve(),
            expect(life=[20, 14], battlefield=[{"name": "Grizzly Bears"}]),
        ],
    ),
    scenario(
        "keyword-offspring",
        ["702.175a", "707.9b"],
        "A creature cast with its offspring cost paid makes a token copy of itself as "
        "it enters, except that the copy is 1/1. The copy has the creature's other "
        "abilities, and its own enters ability triggers.",
        [seat(["Forest"] * 4, ["Offspring Adept"]), seat()],
        [
            cast(0, "Offspring Adept", "yes"),
            resolve(),
            expect(stack=["ability of Offspring Adept", "ability of Offspring Adept"]),
            resolve(times=2),
            expect(
                life=[21, 20],
                stack=["ability of Offspring Adept"],
                battlefield=[
                    {"name": "Offspring Adept", "count": 1, "power": 1, "token": True},
                    {"name": "Offspring Adept", "count": 1, "power": 3, "token": False},
                ],
            ),
            resolve(),
            expect(life=[22, 20], stack=[]),
        ],
    ),
    scenario(
        "keyword-escape",
        ["702.138a", "702.138c", "601.2f"],
        "A card with escape may be cast from its owner's graveyard for its escape "
        "cost, which exiles other cards from the graveyard. A creature that escaped "
        "enters with the counters it escapes with. Without enough other cards it "
        "cannot be cast so.",
        [
            seat(
                ["Mountain", "Mountain"],
                graveyard=["Escape Adept", "Grizzly Bears", "Forest"],
            ),
            seat(),
        ],
        [
            expect(can=[may(0, cast="Escape Adept")]),
            cast(0, "Escape Adept", chosen("Grizzly Bears"), alternative="escape"),
            expect(
                stack=["Escape Adept"],
                graveyard=[0, 0],
                zones=[held("Grizzly Bears", "exile"), held("Forest", "exile")],
            ),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Escape Adept", "power": 3, "counters": {"+1/+1": 1}}
                ]
            ),
        ],
    ),
    scenario(
        "keyword-escape-needs-other-cards",
        ["702.138a"],
        "An escape cost that exiles two other cards cannot be paid with one other card "
        "in the graveyard.",
        [seat(["Mountain", "Mountain"], graveyard=["Escape Adept", "Forest"]), seat()],
        [expect(cannot=[may(0, cast="Escape Adept")])],
    ),
    scenario(
        "keyword-scavenge",
        ["702.97a", "602.5d"],
        "Scavenge exiles the card from its owner's graveyard as a cost and puts +1/+1 "
        "counters equal to its power on target creature, only when its controller "
        "could cast a sorcery.",
        [
            seat(
                ["Forest", "Forest", "Forest", "Grizzly Bears", "Black Adept"],
                graveyard=["Scavenge Adept"],
            ),
            seat(),
        ],
        [
            activate(0, "Scavenge Adept", target("Grizzly Bears")),
            expect(
                stack=["ability of Scavenge Adept"],
                zones=[held("Scavenge Adept", "exile")],
            ),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Grizzly Bears", "power": 5, "counters": {"+1/+1": 3}}
                ]
            ),
        ],
    ),
    scenario(
        "keyword-retrace",
        ["702.81a", "601.2f"],
        "A card with retrace may be cast from its owner's graveyard by discarding a "
        "land card as well as paying its mana cost. It goes back to the graveyard as "
        "it resolves and may be cast again. Without a land card in hand it cannot.",
        [
            seat(
                ["Mountain"] * 4,
                ["Forest", "Grizzly Bears"],
                graveyard=["Retrace Lesson"],
            ),
            seat(),
        ],
        [
            cast(0, "Retrace Lesson", target("player 1")),
            expect(
                hand=[1, 0],
                zones=[held("Forest", "graveyard"), held("Grizzly Bears", "hand")],
                battlefield=[{"name": "Mountain", "count": 2, "tapped": True}],
            ),
            resolve(),
            expect(
                life=[20, 18],
                zones=[held("Retrace Lesson", "graveyard")],
                cannot=[may(0, cast="Retrace Lesson")],
            ),
        ],
    ),
    scenario(
        "keyword-jump-start",
        ["702.133a"],
        "A card with jump-start may be cast from its owner's graveyard by discarding a "
        "card as well as paying its mana cost, and is exiled as it leaves the stack.",
        [
            seat(
                ["Mountain", "Mountain"],
                ["Jump-start Lesson", "Grizzly Bears"],
            ),
            seat(),
        ],
        [
            cast(0, "Jump-start Lesson", target("player 1")),
            resolve(),
            expect(life=[20, 19], zones=[held("Jump-start Lesson", "graveyard")]),
            cast(0, "Jump-start Lesson", target("player 1")),
            expect(hand=[0, 0], zones=[held("Grizzly Bears", "graveyard")]),
            resolve(),
            expect(life=[20, 18], zones=[held("Jump-start Lesson", "exile")]),
        ],
    ),
    scenario(
        "keyword-retrace-with-an-alternative-cost",
        ["702.81a", "118.9", "702.109a"],
        "Retrace gives leave to cast the card from the graveyard, not a cost in place "
        "of its mana cost, so a card cast with retrace may be cast for an alternative "
        "cost as well: dashed from the graveyard for {R} with a land card discarded, "
        "a creature has haste.",
        [
            seat(["Mountain"], ["Forest"], graveyard=["Retrace Dasher"]),
            seat(),
        ],
        [
            cast(0, "Retrace Dasher", alternative="dash"),
            expect(hand=[0, 0], zones=[held("Forest", "graveyard")]),
            resolve(),
            expect(
                battlefield=[{"name": "Retrace Dasher", "keywords": ["haste"]}],
                can_attack=["Retrace Dasher"],
            ),
        ],
    ),
    scenario(
        "keyword-warp-only-from-the-hand",
        ["702.185a", "118.9"],
        "Warp's cost may be paid only for a card cast from its owner's hand: a card "
        "with warp that retrace lets its owner cast from the graveyard may be cast "
        "there for its mana cost, and not warped.",
        [
            seat(["Mountain"] * 3, ["Forest"], graveyard=["Retrace Warper"]),
            seat(),
        ],
        [
            expect(
                can=[may(0, cast="Retrace Warper")],
                cannot=[may(0, cast="Retrace Warper", alternative="warp")],
            ),
        ],
    ),
    scenario(
        "evoked-from-the-command-zone",
        ["118.9", "702.74a", "903.8"],
        "An alternative cost not tied to the hand may be paid for a commander cast "
        "from the command zone, and the commander tax is added to it: a commander "
        "evoked for {W} is evoked again for {W} and {2}.",
        [
            seat(["Plains"] * 4, commander="Evoke Commander"),
            seat(commander="Second Commander"),
        ],
        [
            cast(0, "Evoke Commander", alternative="evoke"),
            expect(battlefield=[{"name": "Plains", "tapped": True, "count": 1}]),
            resolve(times=3),
            expect(life=[43, 40], zones=[held("Evoke Commander", "command")]),
            cast(0, "Evoke Commander", alternative="evoke"),
            expect(battlefield=[{"name": "Plains", "tapped": True, "count": 4}]),
            resolve(times=3),
            expect(life=[46, 40], zones=[held("Evoke Commander", "command")]),
        ],
    ),
    scenario(
        "keyword-warp",
        ["702.185a"],
        "A creature cast from the hand for its warp cost is exiled at the beginning of "
        "the next end step, and its owner may cast it from exile, for its mana cost, "
        "from the next turn on. Cast from exile so, it stays.",
        [
            seat(["Mountain"] * 4, ["Warp Adept"], library=["Mountain"]),
            seat(library=["Island"]),
        ],
        [
            cast(0, "Warp Adept", alternative="warp"),
            resolve(),
            expect(stack=["ability of Warp Adept"]),
            resolve(),
            expect(battlefield=[{"name": "Warp Adept", "power": 4}]),
            begin("end"),
            expect(stack=["ability of Warp Adept"]),
            resolve(),
            expect(
                absent=["Warp Adept"],
                zones=[held("Warp Adept", "exile")],
                cannot=[may(0, cast="Warp Adept")],
            ),
            turn(1),
            turn(0, until="precombat_main"),
            expect(can=[may(0, cast="Warp Adept")]),
            cast(0, "Warp Adept", alternative="warped"),
            expect(battlefield=[{"name": "Mountain", "count": 4, "tapped": True}]),
            resolve(),
            expect(stack=[], battlefield=[{"name": "Warp Adept"}]),
            turn(0, until="end"),
            expect(stack=[], battlefield=[{"name": "Warp Adept"}]),
        ],
    ),
    scenario(
        "keyword-action-time-travel",
        ["701.56a", "702.62b"],
        "To time travel, a player may add or remove a time counter for each suspended "
        "card they own and each permanent they control with a time counter. Removing "
        "a suspended card's last time counter lets it be cast.",
        [
            seat(
                [
                    "Forest",
                    "Island",
                    "Island",
                    {"card": "Vanishing Adept", "counters": {"time": 2}},
                ],
                ["Suspended Wurm", "Time Travel Lesson", "Time Travel Lesson"],
            ),
            seat(),
        ],
        [
            activate(0, "Suspended Wurm"),
            expect(zones=[held("Suspended Wurm", "exile", counters={"time": 2})]),
            cast(0, "Time Travel Lesson"),
            resolve({"number": 2}, {"number": 1}),
            expect(
                zones=[held("Suspended Wurm", "exile", counters={"time": 1})],
                battlefield=[{"name": "Vanishing Adept", "counters": {"time": 3}}],
            ),
            cast(0, "Time Travel Lesson"),
            resolve({"number": 2}, {"number": 0}),
            expect(stack=["ability of Suspended Wurm"]),
            resolve("yes"),
            expect(stack=["Suspended Wurm"]),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Suspended Wurm", "power": 5},
                    {"name": "Vanishing Adept", "counters": {"time": 3}},
                ]
            ),
        ],
    ),
    scenario(
        "keyword-living-metal",
        ["702.161a", "613.1d"],
        "A Vehicle with living metal is an artifact creature during its controller's "
        "turn, and only an artifact during another player's.",
        [
            seat(["Living Metal Hauler"], library=["Plains"]),
            seat(library=["Plains"]),
        ],
        [
            expect(
                battlefield=[
                    {"name": "Living Metal Hauler", "types": ["artifact", "creature"]}
                ],
                can_attack=["Living Metal Hauler"],
            ),
            {"end_turn": {}},
            turn(1, until="precombat_main"),
            expect(
                battlefield=[{"name": "Living Metal Hauler", "types": ["artifact"]}]
            ),
            turn(1),
            turn(0, until="precombat_main"),
            expect(
                battlefield=[
                    {"name": "Living Metal Hauler", "types": ["artifact", "creature"]}
                ]
            ),
        ],
    ),
    scenario(
        "keyword-impending",
        ["702.176a", "613.1d"],
        "A permanent cast for its impending cost enters with its time counters and is "
        "not a creature while it has one. At the beginning of its controller's end "
        "step a time counter is removed, and with the last gone it is a creature.",
        [
            seat(["Island"] * 2, ["Impending Overseer"], library=["Island"] * 2),
            seat(library=["Island"] * 2),
        ],
        [
            cast(0, "Impending Overseer", alternative="impending"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Impending Overseer",
                        "types": ["enchantment"],
                        "counters": {"time": 2},
                    }
                ]
            ),
            begin("end"),
            expect(stack=["ability of Impending Overseer"]),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Impending Overseer",
                        "types": ["enchantment"],
                        "counters": {"time": 1},
                    }
                ]
            ),
            {"end_turn": {}},
            turn(1),
            turn(0, until="end"),
            expect(stack=["ability of Impending Overseer"]),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Impending Overseer",
                        "types": ["enchantment", "creature"],
                        "power": 5,
                        "counters": {},
                    }
                ]
            ),
        ],
    ),
    scenario(
        "keyword-impending-cast-for-its-mana-cost",
        ["702.176a"],
        "A permanent with impending cast for its mana cost enters with no time "
        "counters, is a creature, and loses nothing at its controller's end step.",
        [seat(["Island"] * 5, ["Impending Overseer"]), seat()],
        [
            cast(0, "Impending Overseer"),
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Impending Overseer",
                        "types": ["enchantment", "creature"],
                        "counters": {},
                    }
                ]
            ),
            begin("end"),
            expect(stack=[]),
        ],
    ),
    scenario(
        "keyword-ravenous",
        ["702.156a", "107.3m"],
        "A permanent with ravenous enters with X +1/+1 counters, and when it enters "
        "its controller draws a card if X is 5 or more.",
        [
            seat(
                ["Forest"] * 9, ["Ravenous Adept", "Ravenous Adept"], library=["Forest"]
            ),
            seat(),
        ],
        [
            cast(0, "Ravenous Adept", {"number": 2}),
            resolve(),
            expect(
                stack=[],
                battlefield=[{"name": "Ravenous Adept", "counters": {"+1/+1": 2}}],
            ),
            cast(0, "Ravenous Adept", {"number": 5}),
            resolve(),
            expect(stack=["ability of Ravenous Adept"]),
            resolve(),
            expect(
                hand=[1, 0],
                battlefield=[
                    {"name": "Ravenous Adept", "power": 5, "counters": {"+1/+1": 5}}
                ],
            ),
        ],
    ),
    scenario(
        "keyword-unearth",
        ["702.84a", "602.5d"],
        "Unearth returns the card from its owner's graveyard to the battlefield with "
        "haste, only when they could cast a sorcery, and it is exiled at the beginning "
        "of the next end step.",
        [seat(["Swamp"], graveyard=["Unearth Adept"]), seat()],
        [
            activate(0, "Unearth Adept"),
            resolve(),
            expect(
                battlefield=[{"name": "Unearth Adept", "keywords": ["haste"]}],
                can_attack=["Unearth Adept"],
            ),
            begin("end"),
            expect(stack=["ability of Unearth Adept"]),
            resolve(),
            expect(absent=["Unearth Adept"], zones=[held("Unearth Adept", "exile")]),
        ],
    ),
    scenario(
        "keyword-unearth-leaves-to-exile",
        ["702.84a", "614.1a"],
        "An unearthed creature that would leave the battlefield is exiled instead, "
        "and so is not put into its owner's graveyard when it dies.",
        [
            seat(
                ["Swamp", "Mountain"], ["Lightning Bolt"], graveyard=["Unearth Adept"]
            ),
            seat(),
        ],
        [
            activate(0, "Unearth Adept"),
            resolve(),
            cast(0, "Lightning Bolt", target("Unearth Adept")),
            resolve(),
            expect(absent=["Unearth Adept"], zones=[held("Unearth Adept", "exile")]),
        ],
    ),
    equipped_token(
        "Germ Blade",
        "living weapon",
        "Phyrexian Germ",
        1,
        "702.92a",
        "When an Equipment with living weapon enters, it makes a 0/0 black Phyrexian "
        "Germ creature token and is attached to it.",
    ),
    equipped_token(
        "Rebel Blade",
        "For Mirrodin!",
        "Rebel",
        3,
        "702.163a",
        "When an Equipment with For Mirrodin! enters, it makes a 2/2 red Rebel "
        "creature token and is attached to it.",
    ),
    equipped_token(
        "Hero Blade",
        "job select",
        "Hero",
        2,
        "702.182a",
        "When an Equipment with job select enters, it makes a 1/1 colourless Hero "
        "creature token and is attached to it.",
    ),
    scenario(
        "keyword-living-metal-and-a-later-effect",
        ["702.161a", "613.7", "613.1d"],
        "Living metal's type change applies in the type layer in timestamp order, so "
        "a later effect there wins: a Vehicle with living metal whose types an "
        "instant then sets to artifact alone is no creature during its controller's "
        "turn.",
        [seat(["Living Metal Hauler", "Island"], ["Ossify Lesson"]), seat()],
        [
            expect(
                battlefield=[
                    {"name": "Living Metal Hauler", "types": ["artifact", "creature"]}
                ]
            ),
            cast(0, "Ossify Lesson"),
            resolve(),
            expect(
                battlefield=[{"name": "Living Metal Hauler", "types": ["artifact"]}],
                cannot_attack=["Living Metal Hauler"],
            ),
        ],
    ),
]
