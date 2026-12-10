"""Games of three and four players, and what players pass among them.

Turn order, attacking several players, leaving the game, the limited range of influence,
goad, and the monarch and the initiative, the designations a player takes from another.
"""

from helpers import (
    PLAYER,
    activate,
    attack,
    begin,
    block,
    cast,
    chosen,
    creature,
    expect,
    held,
    instant,
    kw,
    resolve,
    scenario,
    seat,
    target,
    turn,
    turns,
)


def herald(name, whose=None):
    """Make an enchantment whose controller gains 1 life as an upkeep begins.

    That is each upkeep, or with `whose` only their own.
    """
    when = {"step": "upkeep", **({"whose": whose} if whose else {})}
    return dict(
        name=name,
        type="Enchantment",
        cost="{1}{W}",
        types=["enchantment"],
        abilities=[
            {
                "kind": "triggered",
                "when": {"begins": when},
                "effects": [{"gain_life": {"amount": 1}}],
            }
        ],
    )


CARDS = [
    herald("Upkeep Tithe", whose="you"),
    herald("Dawn Herald"),
    herald("Noon Herald"),
    herald("Dusk Herald"),
    instant("Doom Writ", "{B}", [PLAYER], [{"lose": {"who": {"target": 0}}}]),
    instant(
        "Tithe of Blood",
        "{B}",
        [],
        [
            {"lose_life": {"who": "opponents", "amount": 2}},
            {"gain_life": {"amount": 2}},
        ],
        kind="sorcery",
    ),
    instant(
        "Rolling Tremor",
        "{R}",
        [],
        [{"damage": {"amount": 1, "to": "players"}}],
        kind="sorcery",
    ),
    instant(
        "Grim Census",
        "{B}",
        [],
        [{"sacrifice": {"who": "players", "what": {"types": ["creature"]}}}],
    ),
    instant("Mind Tithe", "{B}", [], [{"discard": {"who": "players"}}]),
    instant(
        "Borrowed Grave",
        "{B}",
        [{"objects": {"zone": "graveyard", "types": ["creature"]}}],
        [
            {
                "return": {
                    "what": {"target": 0},
                    "to": "battlefield",
                    "under_your_control": True,
                }
            }
        ],
        kind="sorcery",
    ),
    creature(
        "Raiding Brute",
        "{2}",
        3,
        3,
        {
            "kind": "triggered",
            "when": {"attacks": {"what": "this"}},
            "effects": [
                {"lose_life": {"who": {"controller_of": "defending"}, "amount": 1}}
            ],
        },
    ),
    creature("Gate Sentry", "{2}", 0, 4, kw("defender"), subtypes=("wall",)),
    instant(
        "Initiative Lesson",
        "{1}{W}",
        [],
        [{"designate": {"name": "initiative"}}],
        kind="sorcery",
    ),
    instant(
        "Undercity Lesson",
        "{W}",
        [],
        [{"venture": {"dungeons": ["Undercity"]}}],
        kind="sorcery",
    ),
    instant(
        "Goading Lesson",
        "{R}",
        [{"objects": {"types": ["creature"]}}],
        [{"goad": {"what": {"target": 0}}}],
        kind="sorcery",
    ),
    dict(
        name="Census Walker",
        type="Planeswalker — Tester",
        cost="{3}",
        types=["planeswalker"],
        subtypes=["tester"],
        loyalty=4,
    ),
]

SCENARIOS = [
    scenario(
        "multiplayer-turn-order",
        ["101.4", "103.8", "800.4", "800.4a"],
        "Three players take turns in seat order, and in a game of more than two no "
        "player skips the draw of their first turn. When a player leaves the game, "
        "their cards leave with them and the turn that would have been theirs goes to "
        "the next player still in the game.",
        [
            seat(
                ["Swamp", "Upkeep Tithe"], ["Doom Writ"], library=["Grizzly Bears"] * 3
            ),
            seat(["Upkeep Tithe"], library=["Grizzly Bears"] * 3),
            seat(["Upkeep Tithe"], library=["Grizzly Bears"] * 4),
        ],
        [
            turns(2),
            expect(life=[21, 21, 20], hand=[2, 1, 0], library=[2, 2, 4]),
            cast(0, "Doom Writ", target("player 1")),
            resolve(),
            expect(
                lost=[False, True, False],
                hand=[1, 0, 0],
                library=[2, 0, 4],
                graveyard=[1, 0, 0],
            ),
            turns(3),
            expect(life=[22, 21, 22], hand=[2, 0, 2], library=[1, 0, 2]),
        ],
    ),
    scenario(
        "multiplayer-triggers-in-turn-order",
        ["603.3b", "101.4", "405.5"],
        "Three abilities trigger as the second player's upkeep begins, one for each "
        "player. The active player's goes on the stack first and each other player's "
        "after it in turn order, so the ability of the player who is last in turn "
        "order is on top and resolves first.",
        [seat(["Dawn Herald"]), seat(["Noon Herald"]), seat(["Dusk Herald"])],
        [
            begin("upkeep"),
            expect(
                stack=[
                    "ability of Dawn Herald",
                    "ability of Dusk Herald",
                    "ability of Noon Herald",
                ]
            ),
            resolve(),
            expect(
                life=[21, 20, 20],
                stack=["ability of Dusk Herald", "ability of Noon Herald"],
            ),
            resolve(times=2),
            expect(life=[21, 21, 21], stack=[]),
        ],
        active=1,
    ),
    scenario(
        "multiplayer-attack-several-players",
        ["802", "806", "508.1", "509.1"],
        "The active player's creatures attack two players and a planeswalker at once, "
        "each one what its controller chose for it. The defending player of the "
        "creature attacking the planeswalker is the planeswalker's controller, and "
        "only that player loses life to its ability. Each defending player may block "
        "only the creatures attacking them or their planeswalker, and a creature no "
        "one blocks deals its damage to what it attacks.",
        [
            seat(["Raiding Brute", "Grizzly Bears", "Raging Goblin"]),
            seat(["Grizzly Bears"]),
            seat(["Gate Sentry", "Census Walker"]),
        ],
        [
            begin(
                "declare_attackers",
                attack("Raiding Brute", "Census Walker"),
                attack("Grizzly Bears", "player 2"),
                attack("Raging Goblin", "player 1"),
            ),
            expect(
                stack=["ability of Raiding Brute"],
                battlefield=[
                    {"name": "Raiding Brute", "attacking": True},
                    {"name": "Grizzly Bears", "controller": 0, "attacking": True},
                    {"name": "Raging Goblin", "attacking": True},
                ],
                can_block=[
                    {"creature": "Grizzly Bears (player 1)", "blocks": "Raging Goblin"},
                    {"creature": "Gate Sentry", "blocks": "Raiding Brute"},
                    {"creature": "Gate Sentry", "blocks": "Grizzly Bears (player 0)"},
                ],
                cannot_block=[
                    {"creature": "Grizzly Bears (player 1)", "blocks": "Raiding Brute"},
                    {
                        "creature": "Grizzly Bears (player 1)",
                        "blocks": "Grizzly Bears (player 0)",
                    },
                    {"creature": "Gate Sentry", "blocks": "Raging Goblin"},
                ],
            ),
            resolve(),
            expect(life=[20, 20, 19], stack=[]),
            begin(
                "declare_blockers",
                block("Gate Sentry", "Raiding Brute"),
                block("Grizzly Bears (player 1)", "Raging Goblin"),
            ),
            begin("combat_damage"),
            expect(
                life=[20, 20, 17],
                absent=["Raging Goblin"],
                battlefield=[
                    {"name": "Census Walker", "counters": {"loyalty": 4}},
                    {"name": "Gate Sentry", "damage": 3},
                    {"name": "Grizzly Bears", "controller": 1, "damage": 1},
                ],
            ),
        ],
    ),
    scenario(
        "multiplayer-each-opponent-and-each-player",
        ["102", "806", "800.4", "800.4a"],
        "In a game of four, each opponent of a player is each of the other three, and "
        "each player is all four. A player who has left the game is no longer an "
        "opponent or a player to an effect.",
        [
            seat(
                ["Swamp", "Swamp", "Swamp", "Mountain"],
                ["Tithe of Blood", "Rolling Tremor", "Doom Writ", "Tithe of Blood"],
            ),
            seat(),
            seat(),
            seat(),
        ],
        [
            cast(0, "Tithe of Blood"),
            resolve(),
            expect(life=[22, 18, 18, 18]),
            cast(0, "Rolling Tremor"),
            resolve(),
            expect(life=[21, 17, 17, 17]),
            cast(0, "Doom Writ", target("player 3")),
            resolve(),
            cast(0, "Tithe of Blood"),
            resolve(),
            expect(life=[23, 15, 15, 17], lost=[False, False, False, True]),
        ],
    ),
    scenario(
        "multiplayer-choices-in-turn-order",
        ["101.4"],
        "A spell has each player sacrifice a creature, and another has each player "
        "discard a card. The players choose in turn order from the active player, the "
        "second player, whatever player controls the spell, and then the sacrifices "
        "and the discards are made.",
        [
            seat(
                ["Swamp", "Swamp", "Grizzly Bears", "Raging Goblin"],
                ["Grim Census", "Mind Tithe", "Lightning Bolt", "Raise the Alarm"],
            ),
            seat(["Grizzly Bears", "Raging Goblin"], ["Giant Growth", "Cremate"]),
            seat(["Grizzly Bears", "Raging Goblin"], ["Disenchant", "Threaten"]),
        ],
        [
            cast(0, "Grim Census"),
            resolve(
                chosen("Raging Goblin (player 1)"),
                chosen("Grizzly Bears (player 2)"),
                chosen("Raging Goblin (player 0)"),
            ),
            expect(
                battlefield=[
                    {"name": "Grizzly Bears", "controller": 0, "count": 1},
                    {"name": "Grizzly Bears", "controller": 1, "count": 1},
                    {"name": "Raging Goblin", "controller": 2, "count": 1},
                ],
                graveyard=[2, 1, 1],
            ),
            cast(0, "Mind Tithe"),
            resolve(chosen("Cremate"), chosen("Threaten"), chosen("Lightning Bolt")),
            expect(
                hand=[1, 1, 1],
                graveyard=[4, 2, 2],
                zones=[
                    {"card": "Raise the Alarm", "zone": "hand"},
                    {"card": "Giant Growth", "zone": "hand"},
                    {"card": "Disenchant", "zone": "hand"},
                ],
            ),
        ],
        active=1,
    ),
    scenario(
        "multiplayer-player-leaves-the-game",
        ["800.4", "800.4a", "613.1b"],
        "A player leaves the game while a spell and an ability of theirs are on the "
        "stack. Everything they own leaves the game with them, the spell and the "
        "ability among them. The effect that gave them control of another player's "
        "creature ends, so it goes back to its controller. A creature they control "
        "only because it entered under their control is exiled.",
        [
            seat(["Swamp"], ["Doom Writ"]),
            seat(
                ["Prodigal Pyromancer"],
                ["Threaten", "Borrowed Grave", "Lightning Bolt"],
                library=["Cremate"],
                mana="{R}{R}{R}{R}{B}",
            ),
            seat(["Grizzly Bears"], graveyard=["Raging Goblin"]),
        ],
        [
            cast(
                1, "Threaten", target("Grizzly Bears"), {"spend": "R"}, {"spend": "R"}
            ),
            resolve(),
            cast(1, "Borrowed Grave"),
            resolve(),
            expect(
                battlefield=[
                    {"name": "Grizzly Bears", "controller": 1},
                    {"name": "Raging Goblin", "controller": 1},
                ],
                graveyard=[0, 2, 0],
            ),
            activate(1, "Prodigal Pyromancer", target("player 0")),
            cast(1, "Lightning Bolt", target("player 0")),
            cast(0, "Doom Writ", target("player 1")),
            expect(
                stack=["Doom Writ", "Lightning Bolt", "ability of Prodigal Pyromancer"]
            ),
            resolve(),
            expect(
                stack=[],
                life=[20, 20, 20],
                lost=[False, True, False],
                hand=[0, 0, 0],
                library=[0, 0, 0],
                graveyard=[1, 0, 0],
                battlefield=[{"name": "Grizzly Bears", "controller": 2}],
                absent=["Prodigal Pyromancer", "Raging Goblin"],
                zones=[{"card": "Raging Goblin", "zone": "exile"}],
                nowhere=[
                    "Prodigal Pyromancer",
                    "Threaten",
                    "Borrowed Grave",
                    "Lightning Bolt",
                    "Cremate",
                ],
            ),
        ],
        active=1,
    ),
    scenario(
        "multiplayer-attackers-of-a-player-who-left",
        ["800.4a", "506.4"],
        "A creature attacking a player who leaves the game is removed from combat.",
        [seat(["Grizzly Bears", "Mountain"], ["Lightning Bolt"]), seat(life=3), seat()],
        [
            begin("declare_attackers", attack("Grizzly Bears", "player 1")),
            expect(battlefield=[{"name": "Grizzly Bears", "attacking": True}]),
            cast(0, "Lightning Bolt", target("player 1")),
            resolve(),
            expect(
                lost=[False, True, False],
                battlefield=[{"name": "Grizzly Bears", "attacking": False}],
            ),
        ],
    ),
    scenario(
        "multiplayer-last-player-wins",
        ["104.2a", "104.3", "704.5a", "800.4"],
        "In a game of three, the first player to lose leaves and the game goes on. "
        "When the second loses, the one player left wins.",
        [
            seat(["Swamp", "Mountain"], ["Doom Writ", "Lightning Bolt"]),
            seat(),
            seat(life=3),
        ],
        [
            cast(0, "Doom Writ", target("player 1")),
            resolve(),
            expect(lost=[False, True, False]),
            cast(0, "Lightning Bolt", target("player 2")),
            resolve(),
            expect(lost=[False, True, True], winner=0),
        ],
    ),
    scenario(
        "multiplayer-all-lose-at-once",
        ["104.4a", "704.5a"],
        "Three players at 1 life are each dealt 1 damage by one spell. They lose at "
        "the same moment, and since that is every player left in the game, the game is "
        "a draw and no one has lost.",
        [seat(["Mountain"], ["Rolling Tremor"], life=1), seat(life=1), seat(life=1)],
        [
            cast(0, "Rolling Tremor"),
            resolve(),
            expect(life=[0, 0, 0], drawn=True, lost=[False, False, False]),
        ],
    ),
    scenario(
        "monarch-leaves-the-game",
        ["726.4", "800.4a"],
        "When the monarch leaves the game, the active player becomes the monarch; when "
        "the monarch is the active player, the next player in turn order does.",
        [
            seat(["Swamp"], ["Doom Writ"]),
            seat(["Plains", "Plains"], ["Crowning Lesson"]),
            seat(),
        ],
        [
            cast(1, "Crowning Lesson"),
            resolve(),
            expect(zones=[held("monarch", "command", owner=1)]),
            cast(0, "Doom Writ", target("player 1")),
            resolve(),
            expect(
                lost=[False, True, False], zones=[held("monarch", "command", owner=2)]
            ),
        ],
        active=1,
    ),
    scenario(
        "the-initiative",
        ["727.1", "727.2", "727.3", "309.2a", "309.4a", "309.4c", "309.5a", "701.49a"],
        "A player who takes the initiative ventures into Undercity: it is put into the "
        "command zone with its venture marker in its top room, whose ability triggers. "
        "A creature that deals combat damage to the player with the initiative gives "
        "it to its controller, who ventures; and the player with it ventures again as "
        "their upkeep begins, choosing a room where the arrows fork.",
        [
            seat(
                ["Plains", "Plains"],
                ["Initiative Lesson"],
                library=["Plains", "Plains", "Plains"],
            ),
            seat(["Grizzly Bears"], library=["Forest", "Forest", "Forest"]),
        ],
        [
            cast(0, "Initiative Lesson"),
            resolve(),
            expect(
                stack=["ability of initiative"],
                zones=[held("initiative", "command", owner=0)],
            ),
            resolve(),
            expect(
                stack=["ability of Undercity"],
                zones=[held("Undercity", "command", owner=0, room=0)],
            ),
            resolve(chosen("Plains")),
            expect(hand=[1, 0], library=[2, 3]),
            turn(1, attack("Grizzly Bears", "player 0"), chosen("Forest"), until="end"),
            expect(
                life=[18, 20],
                hand=[1, 2],
                zones=[
                    held("initiative", "command", owner=1),
                    held("Undercity", "command", owner=1, room=0),
                ],
            ),
            turn(0),
            turn(1, until="upkeep"),
            expect(stack=["ability of initiative"]),
            resolve({"number": 1}),
            resolve(),
            expect(
                zones=[held("Undercity", "command", owner=1, room=1)],
                battlefield=[{"name": "Grizzly Bears", "counters": {"+1/+1": 2}}],
            ),
        ],
    ),
    scenario(
        "dungeon-completed",
        ["309.3", "309.5a", "309.6", "309.7", "701.49b"],
        "Each venture moves the marker along an arrow to the next room, whose ability "
        "triggers. Once the marker is in the bottommost room and its ability has "
        "resolved, the dungeon is completed and removed from the game.",
        [
            seat(
                ["Plains"] * 5 + ["Grizzly Bears"],
                ["Undercity Lesson"] * 5,
                library=["Plains", "Plains", "Echo Colossus"],
            ),
            seat(["Gate Sentry"]),
        ],
        [
            cast(0, "Undercity Lesson"),
            resolve(),
            resolve(chosen("Plains")),
            cast(0, "Undercity Lesson"),
            resolve({"number": 1}, target("Grizzly Bears")),
            expect(zones=[held("Undercity", "command", room=1)]),
            resolve(),
            cast(0, "Undercity Lesson"),
            resolve({"number": 3}, target("player 1")),
            resolve(),
            expect(life=[20, 15]),
            cast(0, "Undercity Lesson"),
            resolve(),
            resolve(),
            expect(
                hand=[3, 0],
                library=[1, 0],
                zones=[held("Undercity", "command", room=6)],
            ),
            cast(0, "Undercity Lesson"),
            resolve(),
            expect(
                stack=["ability of Undercity"],
                zones=[held("Undercity", "command", room=8)],
            ),
            resolve(chosen("Echo Colossus")),
            expect(
                stack=[],
                hand=[2, 0],
                nowhere=["Undercity"],
                battlefield=[
                    {
                        "name": "Echo Colossus",
                        "counters": {"+1/+1": 3},
                        "keywords": ["hexproof"],
                    },
                    {"name": "Grizzly Bears", "counters": {"+1/+1": 2}},
                ],
            ),
        ],
    ),
    scenario(
        "goad",
        ["701.15a", "701.15b"],
        "A goaded creature attacks each combat if able, and attacks a player other "
        "than the one who goaded it if able, until that player's next turn.",
        [
            seat(["Mountain"], ["Goading Lesson"], library=["Mountain"] * 2),
            seat(["Grizzly Bears"], library=["Forest"] * 3),
            seat(library=["Forest"] * 2),
        ],
        [
            cast(0, "Goading Lesson"),
            resolve(),
            turn(1),
            expect(life=[20, 20, 18]),
            turn(2),
            turn(0),
            turn(1),
            expect(life=[20, 20, 18]),
        ],
    ),
    scenario(
        "range-of-influence",
        ["801.2", "801.2b", "801.4", "801.10"],
        "With a range of influence of one seat, a player can affect only themselves "
        "and the players beside them: an effect on each opponent leaves out the player "
        "across the table, and nothing of theirs can be targeted.",
        [
            seat(["Swamp", "Swamp", "Swamp"], ["Tithe of Blood", "Plain Ruin"]),
            seat(),
            seat(["Grizzly Bears"]),
            seat(),
        ],
        [
            cast(0, "Tithe of Blood"),
            resolve(),
            expect(life=[22, 18, 20, 18], cannot=[{"player": 0, "cast": "Plain Ruin"}]),
        ],
        range=1,
    ),
]
