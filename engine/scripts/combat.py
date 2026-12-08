"""Combat, the state-based actions, and the turn-based actions of each step."""

from functools import partial

from helpers import (
    CREATURE,
    PLAYER,
    activate,
    assign,
    attack,
    begin,
    block,
    cast,
    chapter,
    chosen,
    creature,
    end_combat,
    end_turn,
    expect,
    gain,
    held,
    instant,
    kw,
    may,
    pair,
    play,
    pump,
    resolve,
    scenario,
    seat,
    static,
    target,
    triggered,
    turn,
    turns,
)

soldier = partial(creature, subtypes=("soldier",))

LANDS = ["Plains", "Plains", "Plains"]


def change(what, *modify):
    """Change objects until the end of the turn."""
    return {"continuous": {"affects": what, "modify": list(modify)}}


def aura_static(*modify):
    """Write the static ability of an Aura or an Equipment.

    The ability changes what the Aura or Equipment is attached to.
    """
    return static({"continuous": {"affects": "attached", "modify": list(modify)}})


OTHERS_YOU_CONTROL = {"types": ["creature"], "controller": "you", "other": True}
PROTECTION_FROM_RED = {
    "kind": "keyword",
    "keyword": "protection",
    "filter": {"colours": ["red"]},
}
PROTECTION_FROM_ARTIFACTS = {
    "kind": "keyword",
    "keyword": "protection",
    "filter": {"types": ["artifact"]},
}

CARDS = [
    soldier("Line Legionary", "{1}{W}", 2, 2),
    soldier("Tall Legionary", "{2}{W}", 3, 3),
    soldier("Wall Legionary", "{1}{W}", 0, 4, kw("defender")),
    soldier("Swift Legionary", "{1}{R}", 2, 2, kw("haste")),
    soldier("Keen Legionary", "{1}{W}", 2, 2, kw("first strike")),
    soldier("Twin Legionary", "{2}{W}", 2, 2, kw("double strike")),
    soldier("Twinstrike Trampler", "{3}{G}", 3, 3, kw("double strike"), kw("trample")),
    soldier("Lethal Legionary", "{B}", 1, 1, kw("deathtouch")),
    soldier("Trampling Legionary", "{3}{G}", 4, 4, kw("trample")),
    soldier("Deadly Trampler", "{2}{B}{G}", 3, 3, kw("trample"), kw("deathtouch")),
    soldier("Vital Legionary", "{1}{W}", 2, 2, kw("lifelink")),
    soldier("Twice-Vital Legionary", "{1}{W}", 2, 2, kw("lifelink"), kw("lifelink")),
    soldier("Menacing Legionary", "{1}{B}", 2, 2, kw("menace")),
    soldier("Winged Legionary", "{1}{W}", 2, 2, kw("flying")),
    soldier("Reaching Legionary", "{1}{G}", 1, 3, kw("reach")),
    soldier("Watchful Legionary", "{1}{W}", 2, 2, kw("vigilance")),
    soldier(
        "Warded Legionary",
        "{1}{U}",
        2,
        2,
        {"kind": "keyword", "keyword": "ward", "cost": {"mana": "{2}"}},
    ),
    soldier("Unyielding Legionary", "{2}{W}", 2, 2, kw("indestructible")),
    soldier("Pure Legionary", "{1}{W}", 2, 2, PROTECTION_FROM_RED),
    soldier(
        "Regrowing Legionary",
        "{1}{G}",
        2,
        2,
        {
            "kind": "activated",
            "cost": {"mana": "{G}"},
            "effects": [{"regenerate": {"what": "this"}}],
        },
    ),
    soldier(
        "Horn Legionary",
        "{1}{W}",
        2,
        2,
        triggered({"attacks": {"what": "this"}}, gain(1)),
    ),
    soldier(
        "Sentry Legionary",
        "{1}{W}",
        1,
        3,
        triggered({"blocks": {"what": "this"}}, gain(1)),
    ),
    soldier(
        "Bait Legionary",
        "{1}{W}",
        2,
        2,
        triggered({"blocked": {"what": "this"}}, gain(2)),
    ),
    soldier(
        "Standard-Bearer Legionary",
        "{1}{W}",
        1,
        1,
        static(
            {
                "continuous": {
                    "affects": {"each": OTHERS_YOU_CONTROL},
                    "modify": [{"add_power_toughness": [0, 1]}],
                }
            }
        ),
    ),
    soldier(
        "Mourning Legionary",
        "{1}{B}",
        1,
        1,
        triggered({"discards": {"who": "you"}}, pump("this", 2, 2)),
    ),
    soldier(
        "Dawn Legionary",
        "{1}{G}",
        1,
        1,
        triggered(
            {"begins": {"step": "upkeep", "whose": "you"}},
            {"add_mana": {"mana": "{G}"}},
        ),
    ),
    soldier(
        "Dusk Legionary",
        "{1}{W}",
        1,
        1,
        triggered({"begins": {"step": "end", "whose": "you"}}, gain(1)),
    ),
    soldier(
        "Legion Captain",
        "{1}{W}",
        2,
        2,
        type="Legendary Creature — Soldier",
        supertypes=["legendary"],
    ),
    soldier(
        "Legion Warlord",
        "{R}",
        7,
        7,
        kw("haste"),
        type="Legendary Creature — Soldier",
        supertypes=["legendary"],
    ),
    instant(
        "Red Strike",
        "{R}",
        [CREATURE],
        [{"damage": {"amount": 3, "to": {"target": 0}}}],
    ),
    instant(
        "Heavy Strike",
        "{1}{R}",
        [CREATURE],
        [{"damage": {"amount": 4, "to": {"target": 0}}}],
    ),
    instant(
        "Hardening Fire",
        "{R}",
        [CREATURE],
        [{"damage": {"amount": 2, "to": {"target": 0}}}, pump({"target": 0}, 0, 2)],
    ),
    instant(
        "Pyre of Ends",
        "{R}",
        [],
        [{"damage": {"amount": 1, "to": "players"}}],
        kind="sorcery",
    ),
    instant(
        "Sudden Edge",
        "{W}",
        [CREATURE],
        [change({"target": 0}, {"gain": [kw("first strike")]})],
    ),
    instant(
        "Blunted Edge",
        "{U}",
        [CREATURE],
        [change({"target": 0}, {"lose": ["first strike"]})],
    ),
    instant(
        "White Shield",
        "{W}",
        [CREATURE],
        [change({"target": 0}, {"gain": [PROTECTION_FROM_RED]})],
    ),
    instant(
        "Iron Ward",
        "{W}",
        [CREATURE],
        [change({"target": 0}, {"gain": [PROTECTION_FROM_ARTIFACTS]})],
    ),
    instant(
        "Legion's End", "{1}{B}", [CREATURE], [{"destroy": {"what": {"target": 0}}}]
    ),
    instant(
        "Final End",
        "{2}{B}",
        [CREATURE],
        [{"destroy": {"what": {"target": 0}, "no_regeneration": True}}],
    ),
    instant("Withering Gaze", "{B}", [CREATURE], [pump({"target": 0}, -3, -3)]),
    instant(
        "Grim Tithe",
        "{B}",
        [],
        [{"sacrifice": {"who": "players", "what": {"types": ["creature"]}}}],
        kind="sorcery",
    ),
    instant(
        "Recall Order",
        "{U}",
        [CREATURE],
        [{"return": {"what": {"target": 0}, "to": "hand"}}],
    ),
    instant(
        "Twin Echo",
        "{U}",
        [{"objects": {"zone": "stack", "types": ["instant", "sorcery"]}}],
        [{"copy_spell": {"what": {"target": 0}}}],
    ),
    instant(
        "Venom Drop",
        "{B}",
        [PLAYER],
        [{"put_counters": {"what": {"target": 0}, "counter": "poison"}}],
        kind="sorcery",
    ),
    dict(
        name="Legion Banner",
        type="Enchantment — Aura",
        cost="{W}",
        types=["enchantment"],
        subtypes=["aura"],
        abilities=[
            {"kind": "enchant", "target": CREATURE},
            aura_static({"add_power_toughness": [1, 1]}),
        ],
    ),
    dict(
        name="Red Blessing",
        type="Enchantment — Aura",
        cost="{R}",
        types=["enchantment"],
        subtypes=["aura"],
        abilities=[
            {"kind": "enchant", "target": CREATURE},
            aura_static({"add_power_toughness": [1, 0]}),
        ],
    ),
    dict(
        name="Legion Blade",
        type="Artifact — Equipment",
        cost="{1}",
        types=["artifact"],
        subtypes=["equipment"],
        abilities=[
            aura_static({"add_power_toughness": [2, 0]}),
            {"kind": "keyword", "keyword": "equip", "cost": {"mana": "{1}"}},
        ],
    ),
    dict(
        name="Legion Rampart",
        type="Artifact — Fortification",
        cost="{1}",
        types=["artifact"],
        subtypes=["fortification"],
        abilities=[{"kind": "keyword", "keyword": "fortify", "cost": {"mana": "{1}"}}],
    ),
    dict(
        name="Legion World",
        type="World Enchantment",
        cost="{2}{W}",
        supertypes=["world"],
        types=["enchantment"],
    ),
    dict(
        name="Far World",
        type="World Enchantment",
        cost="{1}{W}",
        supertypes=["world"],
        types=["enchantment"],
    ),
    dict(
        name="Legion Strategist",
        type="Legendary Planeswalker — Legion",
        cost="{2}{W}",
        supertypes=["legendary"],
        types=["planeswalker"],
        subtypes=["legion"],
        loyalty=2,
    ),
    dict(
        name="Legion Siege",
        type="Battle — Siege",
        cost="{2}{R}",
        types=["battle"],
        subtypes=["siege"],
        defense=3,
    ),
    dict(
        name="Legion Chronicle",
        type="Enchantment — Saga",
        cost="{1}{W}",
        types=["enchantment"],
        subtypes=["saga"],
        abilities=[chapter(1, gain(1)), chapter(2, gain(2))],
    ),
]

COMBAT = [
    scenario(
        "declare-attackers",
        ["508.1", "302.6", "702.10"],
        "Only an untapped creature its controller has controlled since the turn began "
        "may attack, unless it has haste. The creatures declared as attackers become "
        "tapped and deal their damage to the player they attack.",
        [
            seat(
                [
                    "Line Legionary",
                    {"card": "Tall Legionary", "tapped": True},
                    "Forest",
                    "Forest",
                    "Mountain",
                    "Mountain",
                ],
                ["Grizzly Bears", "Swift Legionary"],
            ),
            seat(),
        ],
        [
            cast(0, "Grizzly Bears"),
            resolve(),
            cast(0, "Swift Legionary"),
            resolve(),
            expect(
                can_attack=["Line Legionary", "Swift Legionary"],
                cannot_attack=["Tall Legionary", "Grizzly Bears"],
            ),
            begin(
                "declare_attackers", attack("Line Legionary"), attack("Swift Legionary")
            ),
            expect(
                battlefield=[
                    {"name": "Line Legionary", "attacking": True, "tapped": True},
                    {"name": "Swift Legionary", "attacking": True, "tapped": True},
                    {"name": "Grizzly Bears", "attacking": False, "tapped": False},
                ]
            ),
            begin("declare_blockers"),
            begin("combat_damage"),
            expect(life=[20, 16]),
        ],
    ),
    scenario(
        "attack-a-planeswalker",
        ["508.1", "306", "120.3", "704.5i"],
        "One creature attacks the defending player and another a planeswalker that "
        "player controls. The planeswalker's damage removes its loyalty counters, and "
        "with none left it is put into its owner's graveyard; the player is dealt only "
        "the other creature's damage.",
        [seat(["Line Legionary", "Tall Legionary"]), seat(["Legion Strategist"])],
        [
            begin(
                "declare_attackers",
                attack("Line Legionary", "Legion Strategist"),
                attack("Tall Legionary"),
            ),
            begin("declare_blockers"),
            begin("combat_damage"),
            expect(
                life=[20, 17],
                absent=["Legion Strategist"],
                zones=[held("Legion Strategist", "graveyard")],
            ),
        ],
    ),
    scenario(
        "attack-a-battle",
        ["310", "508.1", "509.1", "310.7", "310.12b"],
        "A player's creature may attack a Siege the player controls, which an opponent "
        "protects; that opponent is the defending player and may block. The damage "
        "removes defense counters, and when the last is removed the Siege's ability "
        "triggers, which exiles it; its controller need not cast it.",
        [seat(["Legion Siege", "Tall Legionary"]), seat(["Line Legionary"])],
        [
            begin("declare_attackers", attack("Tall Legionary", "Legion Siege")),
            expect(can_block=[pair("Line Legionary", "Tall Legionary")]),
            begin("declare_blockers"),
            begin("combat_damage"),
            expect(life=[20, 20], stack=["ability of Legion Siege"]),
            resolve("no"),
            expect(absent=["Legion Siege"], zones=[held("Legion Siege", "exile")]),
        ],
    ),
    scenario(
        "attack-trigger",
        ["508.1", "508.3", "603.3"],
        "An ability that triggers when its creature attacks goes on the stack once "
        "attackers are declared, before any blocker is.",
        [seat(["Horn Legionary", "Line Legionary"]), seat()],
        [
            begin("declare_attackers", attack("Horn Legionary")),
            expect(
                stack=["ability of Horn Legionary"],
                battlefield=[{"name": "Horn Legionary", "attacking": True}],
            ),
            resolve(),
            expect(life=[21, 20], stack=[]),
        ],
    ),
    scenario(
        "two-blockers-divided-damage",
        ["509.1", "510.1c", "510.2"],
        "A tapped creature cannot block. Two creatures block one attacker, whose "
        "controller divides its 3 damage between them as chosen: 1 to the first and 2 "
        "to the second, so only the second dies. Both blockers deal their damage to "
        "the attacker, which dies.",
        [
            seat(["Tall Legionary"]),
            seat(
                [
                    "Line Legionary",
                    "Grizzly Bears",
                    {"card": "Wall Legionary", "tapped": True},
                ]
            ),
        ],
        [
            begin("declare_attackers", attack("Tall Legionary")),
            expect(
                can_block=[pair("Line Legionary", "Tall Legionary")],
                cannot_block=[pair("Wall Legionary", "Tall Legionary")],
            ),
            begin(
                "declare_blockers",
                block("Line Legionary", "Tall Legionary"),
                block("Grizzly Bears", "Tall Legionary"),
            ),
            begin("combat_damage", assign("Tall Legionary", "Line Legionary", 1)),
            expect(
                life=[20, 20],
                absent=["Grizzly Bears", "Tall Legionary"],
                battlefield=[{"name": "Line Legionary", "damage": 1}],
            ),
        ],
    ),
    scenario(
        "blocker-leaves",
        ["509.1h", "510.1c", "702.19"],
        "Two attackers are blocked and both blockers are destroyed before damage. Each "
        "attacker stays blocked: the one without trample deals no damage, and the one "
        "with trample deals all of its damage to the player.",
        [
            seat(
                ["Tall Legionary", "Trampling Legionary", "Mountain", "Mountain"],
                ["Red Strike", "Red Strike"],
            ),
            seat(["Line Legionary", "Grizzly Bears"]),
        ],
        [
            begin(
                "declare_attackers",
                attack("Tall Legionary"),
                attack("Trampling Legionary"),
            ),
            begin(
                "declare_blockers",
                block("Line Legionary", "Tall Legionary"),
                block("Grizzly Bears", "Trampling Legionary"),
            ),
            cast(0, "Red Strike", target("Line Legionary")),
            resolve(),
            cast(0, "Red Strike", target("Grizzly Bears")),
            resolve(),
            expect(absent=["Line Legionary", "Grizzly Bears"]),
            begin("combat_damage"),
            expect(
                life=[20, 16],
                battlefield=[
                    {"name": "Tall Legionary", "attacking": True, "damage": 0}
                ],
            ),
        ],
    ),
    scenario(
        "block-triggers",
        ["509.1", "509.3", "603.3"],
        "Two creatures block one attacker. Each blocker's ability that triggers when "
        "it blocks triggers, and the attacker's ability that triggers when it becomes "
        "blocked triggers once. The active player's ability goes on the stack first, "
        "so it resolves last.",
        [seat(["Bait Legionary"]), seat(["Sentry Legionary", "Sentry Legionary"])],
        [
            begin("declare_attackers", attack("Bait Legionary")),
            begin(
                "declare_blockers",
                block("Sentry Legionary", "Bait Legionary"),
                block("Sentry Legionary", "Bait Legionary"),
            ),
            expect(
                stack=[
                    "ability of Sentry Legionary",
                    "ability of Sentry Legionary",
                    "ability of Bait Legionary",
                ]
            ),
            resolve(times=2),
            expect(life=[20, 22]),
            resolve(),
            expect(life=[22, 22], stack=[]),
        ],
    ),
    scenario(
        "combat-damage-at-once",
        ["510.2", "704.5g"],
        "An attacker and its blocker deal their combat damage at the same moment, so "
        "each deals its damage though the other's is lethal, and both are destroyed.",
        [seat(["Line Legionary"]), seat(["Grizzly Bears"])],
        [
            begin("declare_attackers", attack("Line Legionary")),
            begin("declare_blockers", block("Grizzly Bears", "Line Legionary")),
            begin("combat_damage"),
            expect(
                absent=["Line Legionary", "Grizzly Bears"],
                graveyard=[1, 1],
                life=[20, 20],
            ),
        ],
    ),
    scenario(
        "end-of-combat",
        ["511", "506.4"],
        "When combat ends every creature leaves it: the attacker is no longer "
        "attacking and the blocker no longer blocking. The damage dealt stays marked.",
        [seat(["Tall Legionary"]), seat(["Wall Legionary"])],
        [
            begin("declare_attackers", attack("Tall Legionary")),
            begin("declare_blockers", block("Wall Legionary", "Tall Legionary")),
            begin("combat_damage"),
            expect(
                battlefield=[
                    {"name": "Tall Legionary", "attacking": True},
                    {"name": "Wall Legionary", "blocking": True, "damage": 3},
                ]
            ),
            begin("end_of_combat"),
            end_combat(),
            expect(
                battlefield=[
                    {"name": "Tall Legionary", "attacking": False, "tapped": True},
                    {"name": "Wall Legionary", "blocking": False, "damage": 3},
                ]
            ),
        ],
    ),
    scenario(
        "regenerated-attacker-leaves-combat",
        ["506.4", "701.19", "614.8"],
        "An unblocked attacker that would be destroyed regenerates instead. "
        "Regenerating removes it from combat, so it deals no combat damage.",
        [
            seat(["Regrowing Legionary", "Forest"]),
            seat(["Swamp", "Swamp"], ["Legion's End"]),
        ],
        [
            begin("declare_attackers", attack("Regrowing Legionary")),
            begin("declare_blockers"),
            activate(0, "Regrowing Legionary"),
            resolve(),
            cast(1, "Legion's End"),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Regrowing Legionary", "attacking": False, "tapped": True}
                ]
            ),
            begin("combat_damage"),
            expect(life=[20, 20]),
        ],
    ),
]

KEYWORDS = [
    scenario(
        "first-strike",
        ["702.7", "510.4"],
        "A creature with first strike deals its damage in a combat damage step of its "
        "own, before the creature blocking it. The blocker is destroyed then and deals "
        "no damage in the second step.",
        [seat(["Keen Legionary"]), seat(["Line Legionary"])],
        [
            begin("declare_attackers", attack("Keen Legionary")),
            begin("declare_blockers", block("Line Legionary", "Keen Legionary")),
            begin("combat_damage"),
            expect(
                absent=["Line Legionary"],
                battlefield=[{"name": "Keen Legionary", "damage": 0}],
            ),
            begin("combat_damage"),
            expect(
                battlefield=[{"name": "Keen Legionary", "damage": 0}], life=[20, 20]
            ),
        ],
    ),
    scenario(
        "first-strike-changed-between-steps",
        ["702.7", "510.4"],
        "Between the two combat damage steps a creature that has dealt its "
        "first-strike damage loses first strike, and one that has dealt none gains it. "
        "Neither change matters: the first deals no more damage, and the second deals "
        "its damage in the second step.",
        [
            seat(
                ["Keen Legionary", "Line Legionary", "Plains", "Island"],
                ["Sudden Edge", "Blunted Edge"],
            ),
            seat(),
        ],
        [
            begin(
                "declare_attackers", attack("Keen Legionary"), attack("Line Legionary")
            ),
            begin("declare_blockers"),
            begin("combat_damage"),
            expect(life=[20, 18]),
            cast(0, "Sudden Edge", target("Line Legionary")),
            resolve(),
            cast(0, "Blunted Edge", target("Keen Legionary")),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Line Legionary", "keywords": ["first strike"]},
                    {"name": "Keen Legionary", "not_keywords": ["first strike"]},
                ]
            ),
            begin("combat_damage"),
            expect(life=[20, 16]),
        ],
    ),
    scenario(
        "double-strike",
        ["702.4", "510.4", "702.19"],
        "A creature with double strike deals damage in both combat damage steps. One "
        "that is blocked and destroys its blocker in the first step deals no damage in "
        "the second unless it has trample; with trample it assigns all its damage to "
        "the player once no blocker is left.",
        [
            seat(["Twin Legionary", "Twinstrike Trampler"]),
            seat(["Line Legionary", "Grizzly Bears"]),
        ],
        [
            begin(
                "declare_attackers",
                attack("Twin Legionary"),
                attack("Twinstrike Trampler"),
            ),
            begin(
                "declare_blockers",
                block("Line Legionary", "Twin Legionary"),
                block("Grizzly Bears", "Twinstrike Trampler"),
            ),
            begin("combat_damage"),
            expect(life=[20, 19], absent=["Line Legionary", "Grizzly Bears"]),
            begin("combat_damage"),
            expect(
                life=[20, 16], battlefield=[{"name": "Twin Legionary", "damage": 0}]
            ),
        ],
    ),
    scenario(
        "unblocked-double-strike",
        ["702.4", "510.4"],
        "An unblocked creature with double strike deals its damage to the player "
        "twice.",
        [seat(["Twin Legionary"]), seat()],
        [
            begin("declare_attackers", attack("Twin Legionary")),
            begin("declare_blockers"),
            begin("combat_damage"),
            expect(life=[20, 18]),
            begin("combat_damage"),
            expect(life=[20, 16]),
        ],
    ),
    scenario(
        "trample-counts-marked-damage",
        ["702.19b", "510.1c"],
        "A 4/4 with trample is blocked by a 3/3 that has 2 damage marked on it. Lethal "
        "damage to the blocker is 1, counting the damage already there, so 3 is "
        "assigned to the player.",
        [
            seat(["Trampling Legionary"]),
            seat([{"card": "Tall Legionary", "damage": 2}]),
        ],
        [
            begin("declare_attackers", attack("Trampling Legionary")),
            begin("declare_blockers", block("Tall Legionary", "Trampling Legionary")),
            begin("combat_damage"),
            expect(life=[20, 17], absent=["Tall Legionary"]),
        ],
    ),
    scenario(
        "trample-with-deathtouch",
        ["702.19", "702.2c", "704.5h"],
        "A creature with trample and deathtouch needs to assign only 1 damage to its "
        "blocker for that to be lethal, and the rest goes to the player.",
        [seat(["Deadly Trampler"]), seat(["Tall Legionary"])],
        [
            begin("declare_attackers", attack("Deadly Trampler")),
            begin("declare_blockers", block("Tall Legionary", "Deadly Trampler")),
            begin("combat_damage"),
            expect(life=[20, 18], absent=["Tall Legionary", "Deadly Trampler"]),
        ],
    ),
    scenario(
        "deathtouch",
        ["702.2", "704.5h"],
        "A 1/1 with deathtouch blocks a 3/3. Any damage from a source with deathtouch "
        "is enough, so both are destroyed.",
        [seat(["Tall Legionary"]), seat(["Lethal Legionary"])],
        [
            begin("declare_attackers", attack("Tall Legionary")),
            begin("declare_blockers", block("Lethal Legionary", "Tall Legionary")),
            begin("combat_damage"),
            expect(absent=["Tall Legionary", "Lethal Legionary"]),
        ],
    ),
    scenario(
        "lifelink",
        ["702.15"],
        "Damage from a source with lifelink has its controller gain that much life as "
        "it is dealt, with no ability on the stack, whether it is dealt to a player or "
        "a creature. A creature with two instances of lifelink gains no more.",
        [seat(["Vital Legionary", "Twice-Vital Legionary"]), seat(["Line Legionary"])],
        [
            begin(
                "declare_attackers",
                attack("Vital Legionary"),
                attack("Twice-Vital Legionary"),
            ),
            begin("declare_blockers", block("Line Legionary", "Twice-Vital Legionary")),
            begin("combat_damage"),
            expect(
                life=[24, 18],
                stack=[],
                absent=["Line Legionary", "Twice-Vital Legionary"],
            ),
        ],
    ),
    scenario(
        "menace-lone-blocker",
        ["702.111"],
        "A creature with menace cannot be blocked except by two or more creatures, so "
        "a lone block of it is not made and it deals its damage to the player.",
        [seat(["Menacing Legionary"]), seat(["Line Legionary"])],
        [
            begin("declare_attackers", attack("Menacing Legionary")),
            begin("declare_blockers", block("Line Legionary", "Menacing Legionary")),
            expect(battlefield=[{"name": "Line Legionary", "blocking": False}]),
            begin("combat_damage"),
            expect(life=[20, 18]),
        ],
    ),
    scenario(
        "menace-two-blockers",
        ["702.111", "510.1c"],
        "Two creatures may block a creature with menace together.",
        [seat(["Menacing Legionary"]), seat(["Line Legionary", "Grizzly Bears"])],
        [
            begin("declare_attackers", attack("Menacing Legionary")),
            begin(
                "declare_blockers",
                block("Line Legionary", "Menacing Legionary"),
                block("Grizzly Bears", "Menacing Legionary"),
            ),
            begin("combat_damage"),
            expect(
                life=[20, 20],
                absent=["Menacing Legionary", "Line Legionary"],
                battlefield=[{"name": "Grizzly Bears", "damage": 0}],
            ),
        ],
    ),
    scenario(
        "flying-and-reach",
        ["702.9", "702.17"],
        "A creature with flying can be blocked only by creatures with flying or reach, "
        "and may itself block a creature without flying.",
        [
            seat(["Winged Legionary", "Line Legionary"]),
            seat(["Reaching Legionary", "Grizzly Bears", "Winged Legionary"]),
        ],
        [
            expect(
                can_block=[
                    pair("Reaching Legionary", "Winged Legionary (player 0)"),
                    pair("Winged Legionary (player 1)", "Winged Legionary (player 0)"),
                    pair("Winged Legionary (player 1)", "Line Legionary"),
                ],
                cannot_block=[pair("Grizzly Bears", "Winged Legionary (player 0)")],
            ),
            begin("declare_attackers", attack("Winged Legionary")),
            begin("declare_blockers", block("Reaching Legionary", "Winged Legionary")),
            begin("combat_damage"),
            expect(
                life=[20, 20],
                battlefield=[
                    {"name": "Reaching Legionary", "damage": 2},
                    {"name": "Winged Legionary", "controller": 0, "damage": 1},
                ],
            ),
        ],
    ),
    scenario(
        "vigilance",
        ["702.20", "508.1f"],
        "A creature with vigilance does not become tapped when it attacks; one without "
        "it does.",
        [seat(["Watchful Legionary", "Line Legionary"]), seat()],
        [
            begin(
                "declare_attackers",
                attack("Watchful Legionary"),
                attack("Line Legionary"),
            ),
            expect(
                battlefield=[
                    {"name": "Watchful Legionary", "attacking": True, "tapped": False},
                    {"name": "Line Legionary", "attacking": True, "tapped": True},
                ]
            ),
            begin("combat_damage"),
            expect(life=[20, 16]),
        ],
    ),
    scenario(
        "defender",
        ["702.3"],
        "A creature with defender cannot attack, and may still block.",
        [seat(["Wall Legionary", "Line Legionary"]), seat(["Tall Legionary"])],
        [
            expect(
                cannot_attack=["Wall Legionary"],
                can_attack=["Line Legionary"],
                can_block=[pair("Wall Legionary", "Tall Legionary")],
            ),
        ],
    ),
    scenario(
        "protection-from-targets",
        ["702.16"],
        "A creature with protection from red cannot be the target of a red spell, so a "
        "red spell that can target only a creature cannot be cast with that creature "
        "as the only one.",
        [seat(["Pure Legionary"]), seat(["Mountain"], ["Red Strike"])],
        [
            expect(cannot=[may(1, cast="Red Strike")]),
        ],
    ),
    scenario(
        "protection-in-combat",
        ["702.16"],
        "A creature with protection from red cannot be blocked by a red creature, and "
        "may block one. The red creature's damage to it is prevented.",
        [seat(["Pure Legionary"]), seat(["Raging Goblin"])],
        [
            expect(
                cannot_block=[pair("Raging Goblin", "Pure Legionary")],
                can_block=[pair("Pure Legionary", "Raging Goblin")],
            ),
            begin("declare_attackers", attack("Raging Goblin", "player 0")),
            begin("declare_blockers", block("Pure Legionary", "Raging Goblin")),
            begin("combat_damage"),
            expect(
                absent=["Raging Goblin"],
                battlefield=[{"name": "Pure Legionary", "damage": 0}],
            ),
        ],
        active=1,
    ),
    scenario(
        "protection-sheds-attachments",
        ["702.16", "704.5m", "704.5n"],
        "A creature that gains protection from red can no longer be enchanted by a red "
        "Aura, which is put into its owner's graveyard. One that gains protection from "
        "artifacts can no longer be equipped by an Equipment, which comes off and "
        "stays on the battlefield.",
        [
            seat(
                [
                    "Line Legionary",
                    {"card": "Red Blessing", "attached_to": "Line Legionary"},
                    {"card": "Legion Blade", "attached_to": "Line Legionary"},
                    "Plains",
                    "Plains",
                ],
                ["White Shield", "Iron Ward"],
            ),
            seat(),
        ],
        [
            expect(
                battlefield=[{"name": "Line Legionary", "power": 5, "toughness": 2}]
            ),
            cast(0, "White Shield"),
            resolve(),
            expect(
                absent=["Red Blessing"],
                zones=[held("Red Blessing", "graveyard")],
                battlefield=[
                    {"name": "Line Legionary", "power": 4},
                    {"name": "Legion Blade", "attached_to": "Line Legionary"},
                ],
            ),
            cast(0, "Iron Ward"),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Line Legionary", "power": 2},
                    {"name": "Legion Blade", "attached_to": ""},
                ]
            ),
        ],
    ),
    scenario(
        "ward",
        ["702.21"],
        "When a creature with ward {2} becomes the target of an opponent's spell, the "
        "spell is countered unless its controller pays {2}. Unpaid, the spell is "
        "countered; paid, it resolves.",
        [
            seat(["Warded Legionary"]),
            seat(
                ["Mountain", "Mountain", "Mountain", "Mountain"],
                ["Red Strike", "Red Strike"],
            ),
        ],
        [
            cast(1, "Red Strike"),
            expect(stack=["ability of Warded Legionary", "Red Strike"]),
            resolve("no"),
            expect(
                stack=[],
                graveyard=[0, 1],
                battlefield=[{"name": "Warded Legionary", "damage": 0}],
            ),
            cast(1, "Red Strike"),
            resolve("yes"),
            expect(stack=["Red Strike"]),
            resolve(),
            expect(absent=["Warded Legionary"], stack=[]),
        ],
    ),
    scenario(
        "indestructible",
        ["702.12", "704.5g", "701.21"],
        "An indestructible creature is not destroyed by an effect that destroys it or "
        "by lethal damage, which stays marked on it. It can still be sacrificed.",
        [
            seat(["Unyielding Legionary", "Swamp"], ["Grim Tithe"]),
            seat(
                ["Swamp", "Swamp", "Mountain", "Mountain"],
                ["Legion's End", "Heavy Strike"],
            ),
        ],
        [
            cast(1, "Legion's End"),
            resolve(),
            cast(1, "Heavy Strike"),
            resolve(),
            expect(battlefield=[{"name": "Unyielding Legionary", "damage": 4}]),
            cast(0, "Grim Tithe"),
            resolve(),
            expect(
                absent=["Unyielding Legionary"],
                zones=[held("Unyielding Legionary", "graveyard")],
            ),
        ],
    ),
    scenario(
        "regeneration",
        ["701.19", "614.8"],
        "A creature that would be destroyed regenerates instead: it becomes tapped and "
        "its damage is removed. An effect that says it cannot be regenerated destroys "
        "it in spite of the shield.",
        [
            seat([{"card": "Regrowing Legionary", "damage": 1}, "Forest", "Forest"]),
            seat(
                ["Swamp", "Swamp", "Swamp", "Swamp", "Swamp"],
                ["Legion's End", "Final End"],
            ),
        ],
        [
            activate(0, "Regrowing Legionary"),
            resolve(),
            cast(1, "Legion's End"),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Regrowing Legionary", "tapped": True, "damage": 0}
                ]
            ),
            activate(0, "Regrowing Legionary"),
            resolve(),
            cast(1, "Final End"),
            resolve(),
            expect(
                absent=["Regrowing Legionary"],
                zones=[held("Regrowing Legionary", "graveyard")],
            ),
        ],
    ),
]

STATE_BASED = [
    scenario(
        "no-life-left",
        ["704.5a"],
        "A player with 0 or less life loses the game.",
        [seat(["Mountain"], ["Lightning Bolt"]), seat(life=3)],
        [
            cast(0, "Lightning Bolt", target("player 1")),
            resolve(),
            expect(life=[20, 0], lost=[False, True]),
        ],
    ),
    scenario(
        "draw-from-empty-library",
        ["704.5b", "504.1"],
        "A player who draws from an empty library loses the next time state-based "
        "actions are checked. A player whose library is empty and who draws nothing "
        "does not lose.",
        [seat(), seat()],
        [
            begin("draw"),
            expect(lost=[True, False]),
        ],
    ),
    scenario(
        "ten-poison-counters",
        ["704.5c"],
        "A player with ten or more poison counters loses the game.",
        [seat(["Swamp"], ["Venom Drop"]), seat(counters={"poison": 9})],
        [
            cast(0, "Venom Drop", target("player 1")),
            resolve(),
            expect(counters=[{}, {"poison": 10}], lost=[False, True]),
        ],
    ),
    scenario(
        "token-leaves-the-battlefield",
        ["704.5d", "111"],
        "A token returned to its owner's hand ceases to exist: the hand gains no card.",
        [
            seat(["Plains", "Plains", "Island"], ["Raise the Alarm", "Recall Order"]),
            seat(),
        ],
        [
            cast(0, "Raise the Alarm"),
            resolve(),
            cast(0, "Recall Order", target("Soldier")),
            resolve(),
            expect(
                hand=[0, 0],
                graveyard=[2, 0],
                battlefield=[{"name": "Soldier", "count": 1}],
            ),
        ],
    ),
    scenario(
        "spell-copy-leaves-the-stack",
        ["704.5e", "707"],
        "A copy of a spell deals its damage and then ceases to exist instead of going "
        "to a graveyard.",
        [seat(["Mountain", "Island"], ["Lightning Bolt", "Twin Echo"]), seat()],
        [
            cast(0, "Lightning Bolt", target("player 1")),
            cast(0, "Twin Echo"),
            resolve("no"),
            expect(stack=["Lightning Bolt", "Lightning Bolt"]),
            resolve(times=2),
            expect(life=[20, 14], stack=[], graveyard=[2, 0]),
        ],
    ),
    scenario(
        "zero-toughness",
        ["704.5f", "702.12", "701.19"],
        "A creature with 0 or less toughness is put into its owner's graveyard. It is "
        "not destroyed, so neither indestructible nor a regeneration shield keeps it "
        "on the battlefield.",
        [
            seat(["Unyielding Legionary", "Regrowing Legionary", "Forest"]),
            seat(["Swamp", "Swamp"], ["Withering Gaze", "Withering Gaze"]),
        ],
        [
            activate(0, "Regrowing Legionary"),
            resolve(),
            cast(1, "Withering Gaze", target("Unyielding Legionary")),
            resolve(),
            cast(1, "Withering Gaze"),
            resolve(),
            expect(
                absent=["Unyielding Legionary", "Regrowing Legionary"], graveyard=[2, 2]
            ),
        ],
    ),
    scenario(
        "legend-rule",
        ["704.5j", "201.2a"],
        "A player who controls two legendary permanents with the same name chooses one "
        "to keep, and the other is put into its owner's graveyard. The player may keep "
        "the newer one.",
        [
            seat(
                [
                    {"card": "Legion Captain", "counters": {"+1/+1": 1}},
                    "Plains",
                    "Plains",
                ],
                ["Legion Captain"],
            ),
            seat(),
        ],
        [
            cast(0, "Legion Captain"),
            resolve({"place": 1}),
            expect(
                battlefield=[
                    {"name": "Legion Captain", "count": 1, "counters": {}, "power": 2}
                ],
                graveyard=[1, 0],
            ),
        ],
    ),
    scenario(
        "world-rule",
        ["704.5k"],
        "When two permanents with the world supertype are on the battlefield, all but "
        "the newest are put into their owners' graveyards.",
        [seat(["Plains", "Plains"], ["Far World"]), seat(["Legion World"])],
        [
            cast(0, "Far World"),
            resolve(),
            expect(
                absent=["Legion World"],
                battlefield=[{"name": "Far World"}],
                zones=[held("Legion World", "graveyard")],
            ),
        ],
    ),
    scenario(
        "aura-left-with-nothing",
        ["704.5m", "704.3"],
        "When the creature an Aura enchants dies, the Aura is attached to nothing and "
        "is put into its owner's graveyard the next time state-based actions are "
        "checked.",
        [
            seat(
                [
                    "Line Legionary",
                    {"card": "Legion Banner", "attached_to": "Line Legionary"},
                ]
            ),
            seat(["Mountain"], ["Red Strike"]),
        ],
        [
            expect(
                battlefield=[{"name": "Line Legionary", "power": 3, "toughness": 3}]
            ),
            cast(1, "Red Strike"),
            resolve(),
            expect(absent=["Line Legionary", "Legion Banner"], graveyard=[2, 1]),
        ],
    ),
    scenario(
        "illegal-attachments-come-off",
        ["704.5n", "704.5p"],
        "An Equipment attached to a land, a Fortification attached to a creature, and "
        "a creature attached to a creature each become unattached and stay on the "
        "battlefield.",
        [
            seat(
                [
                    "Line Legionary",
                    "Plains",
                    {"card": "Legion Blade", "attached_to": "Plains"},
                    {"card": "Legion Rampart", "attached_to": "Line Legionary"},
                    {"card": "Grizzly Bears", "attached_to": "Line Legionary"},
                ]
            ),
            seat(),
        ],
        [
            resolve(),
            expect(
                battlefield=[
                    {"name": "Legion Blade", "attached_to": ""},
                    {"name": "Legion Rampart", "attached_to": ""},
                    {"name": "Grizzly Bears", "attached_to": ""},
                    {"name": "Line Legionary", "power": 2},
                ]
            ),
        ],
    ),
    scenario(
        "counters-cancel",
        ["704.5q", "122.3"],
        "A permanent with both +1/+1 and -1/-1 counters has as many of each removed as "
        "the smaller number.",
        [
            seat([{"card": "Line Legionary", "counters": {"+1/+1": 2, "-1/-1": 1}}]),
            seat(),
        ],
        [
            resolve(),
            expect(
                battlefield=[
                    {
                        "name": "Line Legionary",
                        "counters": {"+1/+1": 1},
                        "power": 3,
                        "toughness": 3,
                    }
                ]
            ),
        ],
    ),
    scenario(
        "saga-finished",
        ["704.5s", "715"],
        "A Saga whose lore counters reach its last chapter stays on the battlefield "
        "while that chapter's ability is on the stack, and is sacrificed once it has "
        "left.",
        [seat([{"card": "Legion Chronicle", "counters": {"lore": 1}}]), seat()],
        [
            begin("precombat_main"),
            expect(
                stack=["ability of Legion Chronicle"],
                battlefield=[{"name": "Legion Chronicle"}],
            ),
            resolve(),
            expect(
                life=[22, 20],
                absent=["Legion Chronicle"],
                zones=[held("Legion Chronicle", "graveyard")],
            ),
        ],
    ),
    scenario(
        "twenty-one-commander-damage",
        ["704.6c", "903"],
        "A player dealt 21 or more combat damage by one commander over the game loses, "
        "though the player has life left.",
        [
            seat(["Mountain"], library=LANDS, commander="Legion Warlord"),
            seat(life=40, library=LANDS),
        ],
        [
            cast(0, "Legion Warlord"),
            resolve(),
            begin("declare_attackers", attack("Legion Warlord")),
            begin("combat_damage"),
            end_combat(),
            turn(1),
            turn(0, attack("Legion Warlord")),
            expect(life=[20, 26], lost=[False, False]),
            turn(1),
            turn(0, attack("Legion Warlord")),
            expect(life=[20, 19], lost=[False, True]),
        ],
    ),
    scenario(
        "commander-to-command-zone",
        ["704.6d", "903"],
        "A commander put into a graveyard is moved to the command zone.",
        [
            seat(["Mountain"], commander="Legion Warlord"),
            seat(["Swamp", "Swamp"], ["Legion's End"]),
        ],
        [
            cast(0, "Legion Warlord"),
            resolve(),
            cast(1, "Legion's End"),
            resolve(),
            expect(
                absent=["Legion Warlord"],
                stack=[],
                graveyard=[0, 1],
                zones=[held("Legion Warlord", "command")],
            ),
        ],
    ),
    scenario(
        "state-based-actions-again",
        ["704.3"],
        "State-based actions are performed together and then checked again. The "
        "creature that gives another +0/+1 dies, and only on the second check does the "
        "other, with 2 damage, die.",
        [
            seat(["Mountain"], ["Lightning Bolt"]),
            seat(
                ["Standard-Bearer Legionary", {"card": "Line Legionary", "damage": 2}]
            ),
        ],
        [
            expect(battlefield=[{"name": "Line Legionary", "toughness": 3}]),
            cast(0, "Lightning Bolt", target("Standard-Bearer Legionary")),
            resolve(),
            expect(
                absent=["Standard-Bearer Legionary", "Line Legionary"], graveyard=[1, 2]
            ),
        ],
    ),
    scenario(
        "all-players-lose-at-once",
        ["104.4a", "704.5a"],
        "Both players are dealt their last life at the same moment and lose together, "
        "and a game all of whose players lose at once is a draw.",
        [seat(["Mountain"], ["Pyre of Ends"], life=1), seat(life=1)],
        [
            cast(0, "Pyre of Ends"),
            resolve(),
            expect(life=[0, 0], drawn=True),
        ],
    ),
    scenario(
        "no-checks-while-resolving",
        ["704.4"],
        "A spell deals 2 damage to a 2/2 and then gives it +0/+2. State-based actions "
        "are not checked while the spell resolves, and when they are the creature has "
        "toughness 4, so it survives.",
        [seat(["Mountain"], ["Hardening Fire"]), seat(["Line Legionary"])],
        [
            cast(0, "Hardening Fire"),
            resolve(),
            expect(
                battlefield=[{"name": "Line Legionary", "damage": 2, "toughness": 4}]
            ),
        ],
    ),
]

TURN_BASED = [
    scenario(
        "untap-step",
        ["502.3", "703.4c"],
        "As the active player's turn begins, that player's permanents untap; another "
        "player's do not.",
        [
            seat(
                [
                    {"card": "Line Legionary", "tapped": True},
                    {"card": "Plains", "tapped": True},
                ]
            ),
            seat([{"card": "Mountain", "tapped": True}]),
        ],
        [
            turn(0, until="upkeep"),
            expect(
                battlefield=[
                    {"name": "Line Legionary", "tapped": False},
                    {"name": "Plains", "tapped": False},
                    {"name": "Mountain", "tapped": True},
                ]
            ),
        ],
        active=1,
    ),
    scenario(
        "draw-step",
        ["504.1", "703.4d"],
        "The active player draws a card as the draw step begins.",
        [seat(library=["Plains", "Island"]), seat(library=["Plains"])],
        [
            turn(0, until="precombat_main"),
            expect(hand=[1, 0], library=[1, 1]),
        ],
    ),
    scenario(
        "first-player-skips-draw",
        ["103.8a", "504.1"],
        "In a two-player game the player who goes first skips the draw of the first "
        "turn; the other player draws in the second.",
        [seat(library=["Plains", "Plains"]), seat(library=["Plains", "Plains"])],
        [
            turns(2),
            expect(hand=[0, 1], library=[2, 1]),
        ],
    ),
    scenario(
        "summoning-sickness-wears-off",
        ["302.6"],
        "A creature that came under its controller's control this turn cannot attack. "
        "From that player's next turn it may.",
        [
            seat(["Forest", "Forest"], ["Grizzly Bears"], library=LANDS),
            seat(library=LANDS),
        ],
        [
            cast(0, "Grizzly Bears"),
            resolve(),
            expect(cannot_attack=["Grizzly Bears"]),
            turn(1),
            expect(cannot_attack=["Grizzly Bears"]),
            turn(0, until="beginning_of_combat"),
            expect(can_attack=["Grizzly Bears"]),
        ],
    ),
    scenario(
        "one-land-a-turn",
        ["305.2", "701.18a"],
        "A player may play one land on each of their turns, and a second only on a "
        "later turn.",
        [seat(hand=["Plains", "Island"], library=LANDS), seat(library=LANDS)],
        [
            play(0, "Plains"),
            expect(cannot=[may(0, play="Island")]),
            turn(1),
            turn(0, until="precombat_main"),
            expect(can=[may(0, play="Island")]),
        ],
    ),
    scenario(
        "mana-empties",
        ["500.4", "503"],
        "Mana added during the upkeep stays in the pool while the step lasts and "
        "empties as the step ends.",
        [seat(["Dawn Legionary"], library=LANDS), seat(library=LANDS)],
        [
            turn(0, until="upkeep"),
            expect(stack=["ability of Dawn Legionary"]),
            resolve(),
            expect(pool=[1, 0]),
            turn(0, until="draw"),
            expect(pool=[0, 0], stack=[]),
        ],
    ),
    scenario(
        "end-step-trigger",
        ["513", "503"],
        "An ability that triggers at the beginning of its controller's end step "
        "triggers on that player's turn and not on another player's.",
        [seat(["Dusk Legionary"], library=LANDS), seat(library=LANDS)],
        [
            turn(0),
            expect(life=[21, 20]),
            turn(1),
            expect(life=[21, 20]),
        ],
    ),
    scenario(
        "cleanup-discard",
        ["514.1", "402.2"],
        "In the cleanup step the active player discards down to seven cards.",
        [seat(hand=["Plains"] * 6 + ["Island"] * 3), seat()],
        [
            end_turn(chosen("Island"), chosen("Island")),
            expect(hand=[7, 0], graveyard=[2, 0]),
        ],
    ),
    scenario(
        "cleanup-damage-and-effects-end-together",
        ["514.2"],
        "A 2/2 made 5/5 until the end of the turn has 4 damage marked on it. In the "
        "cleanup step the damage is removed and the effect ends at the same moment, so "
        "it survives.",
        [
            seat(["Grizzly Bears", "Forest"], ["Giant Growth"]),
            seat(["Mountain", "Mountain"], ["Heavy Strike"]),
        ],
        [
            cast(0, "Giant Growth"),
            resolve(),
            cast(1, "Heavy Strike"),
            resolve(),
            expect(battlefield=[{"name": "Grizzly Bears", "power": 5, "damage": 4}]),
            end_turn(),
            expect(
                battlefield=[
                    {"name": "Grizzly Bears", "power": 2, "toughness": 2, "damage": 0}
                ]
            ),
        ],
    ),
    scenario(
        "cleanup-step-again",
        ["514.3a"],
        "A discard in the cleanup step triggers an ability, so the players get "
        "priority and the ability resolves; another cleanup step follows, in which its "
        "effect until the end of the turn ends.",
        [seat(["Mourning Legionary"], ["Plains"] * 8), seat()],
        [
            end_turn(chosen("Plains")),
            expect(
                hand=[7, 0],
                stack=[],
                battlefield=[
                    {"name": "Mourning Legionary", "power": 1, "toughness": 1}
                ],
            ),
        ],
    ),
]

SCENARIOS = COMBAT + KEYWORDS + STATE_BASED + TURN_BASED
