"""Flesh and Blood's cards and scenarios.

The first nine cards are the platform's catalog fixture, with its values and, as there,
no rules text. The rest are made up to show the rules a scenario cites. Cards are named
by item id, since the cards of a pitch triplet share a name. Every rule number is the
comprehensive rules'.
"""

import write

COLOURS = {1: "red", 2: "yellow", 3: "blue"}
ATTACKING = {"objects": {"attacking": True, "controller": "you"}}


def qualifier(card):
    """Name the colour a list tells a card from the others of its name by.

    It is the colour of the card's pitch, if it has one.
    """
    return COLOURS.get(card.get("pitch"))


def item(card):
    """Make a card's item id: its name, and its colour when it has a pitch."""
    slug = write.slug(card["name"])
    return f"{slug}-{qualifier(card)}" if qualifier(card) else slug


def card(
    name,
    kinds,
    classes=("generic",),
    subtypes=(),
    abilities=(),
    metatypes=(),
    **values,
):
    """Make a card; its classes and talents are supertypes, as a type box lists them.

    A generic card's type box says so, and it has no supertypes (2.14.1a). Its metatypes
    come first in the type box (2.6.3). A card with a pitch has the colour strip that
    pitch is printed with (2.1.2a).
    """
    kind_words = " ".join(
        word.title() for word in [*metatypes, *classes, *kinds, *subtypes]
    )
    supertypes = [word for word in classes if word != "generic"]
    made = dict(
        name=name, type=kind_words, supertypes=supertypes, types=list(kinds), **values
    )
    if "pitch" in values:
        made["colours"] = [COLOURS[values["pitch"]]]
    if metatypes:
        made["metatypes"] = list(metatypes)
    if subtypes:
        made["subtypes"] = list(subtypes)
    if abilities:
        made["abilities"] = list(abilities)
    return made


def attack(name, cost, power, pitch, *abilities, **values):
    """Make a generic attack action card that defends for 2."""
    return card(
        name,
        ["action"],
        subtypes=["attack"],
        abilities=abilities,
        cost=cost,
        power=power,
        defense=2,
        pitch=pitch,
        **values,
    )


def kw(word, amount=None):
    """Make a keyword ability, with the number it is written with if it has one."""
    if amount is None:
        return {"kind": "keyword", "keyword": word}
    return {"kind": "keyword", "keyword": word, "amount": amount}


def weapon_attack(cost):
    """Make a weapon's once-a-turn action ability that attacks."""
    return {
        "kind": "activated",
        "cost": {"mana": cost},
        "effects": [{"attack": {}}],
        "sorcery": True,
        "once_per_turn": True,
    }


def does(*effects, targets=()):
    """Make a card's resolution ability: its effects, and its targets if it has any."""
    ability = {"kind": "spell", "effects": list(effects)}
    if targets:
        ability = {"kind": "spell", "targets": list(targets), "effects": list(effects)}
    return ability


def values(card):
    """Give a card's values as a behaviour inside another holds them.

    That is all of them but its type box.
    """
    return {key: value for key, value in card.items() if key != "type"}


SPARK = card("Spark", ["token"], subtypes=["aura"])

CARDS = [
    attack("Ember Strike", "{1}", 4, 1),
    attack("Ember Strike", "{1}", 3, 2),
    attack("Ember Strike", "{1}", 2, 3),
    card(
        "Aria, Edge of Dawn",
        ["hero"],
        classes=("light", "warrior"),
        life=40,
        intellect=4,
    ),
    card("Gilded Wing", ["action"], classes=("light", "warrior"), cost="{1}", pitch=2),
    SPARK,
    card("Overreach", ["instant"], cost="{1}", pitch=3),
    card("Plated Gauntlet", ["equipment"], subtypes=["arms"], defense=1),
    card(
        "Steel Saber",
        ["weapon"],
        classes=("warrior",),
        subtypes=["sword", "1h"],
        power=2,
    ),
    card(
        "Brisk Recruit",
        ["hero"],
        classes=("light", "warrior"),
        subtypes=["young"],
        life=20,
        intellect=4,
    ),
    attack("Quick Jab", "{0}", 3, 1, kw("go again")),
    attack("Heavy Blow", "{2}", 6, 1, kw("dominate")),
    card("Steady Guard", ["defense reaction"], cost="{0}", defense=3, pitch=3),
    card(
        "Sharpen",
        ["attack reaction"],
        cost="{0}",
        defense=2,
        pitch=2,
        abilities=[
            does(
                {
                    "continuous": {
                        "affects": {"target": 0},
                        "modify": [{"add_power_toughness": [2, 0]}],
                    }
                },
                targets=[ATTACKING],
            )
        ],
    ),
    card(
        "Second Wind",
        ["action"],
        cost="{0}",
        defense=2,
        pitch=3,
        abilities=[does({"gain_life": {"amount": 1}}), kw("go again")],
    ),
    card(
        "Training Blade",
        ["weapon"],
        subtypes=["sword", "1h"],
        power=1,
        abilities=[weapon_attack("{1}")],
    ),
    card(
        "Brittle Helm",
        ["equipment"],
        subtypes=["head"],
        defense=2,
        abilities=[kw("blade break")],
    ),
    card(
        "Worn Vambrace",
        ["equipment"],
        subtypes=["arms"],
        defense=2,
        abilities=[kw("battleworn")],
    ),
    card(
        "Tempered Greaves",
        ["equipment"],
        subtypes=["legs"],
        defense=1,
        abilities=[kw("temper")],
    ),
    card(
        "Flick",
        ["instant"],
        cost="{1}",
        defense=2,
        pitch=3,
        abilities=[
            does(
                {"damage": {"amount": 1, "to": {"target": 0}}},
                targets=[{"players": True}],
            )
        ],
    ),
    card(
        "Twin Flare",
        ["instant"],
        cost="{1}",
        defense=2,
        pitch=3,
        abilities=[does({"damage": {"amount": 1, "to": "players"}})],
    ),
    card(
        "Kindle",
        ["action"],
        cost="{0}",
        defense=2,
        pitch=2,
        abilities=[
            does({"create_tokens": {"token": values(SPARK)}}),
            kw("go again"),
        ],
    ),
    card(
        "Scholar's Rite",
        ["action"],
        classes=("wizard",),
        cost="{0}",
        defense=2,
        pitch=3,
    ),
    card(
        "Great Maul",
        ["weapon"],
        subtypes=["hammer", "2h"],
        power=4,
        abilities=[weapon_attack("{2}")],
    ),
    card(
        "Stout Cuirass",
        ["equipment"],
        subtypes=["chest"],
        defense=1,
        abilities=[kw("arcane barrier", 1)],
    ),
    card("Quick Greaves", ["equipment"], subtypes=["legs"], defense=1),
    card(
        "Brace",
        ["instant"],
        cost="{0}",
        pitch=3,
        abilities=[
            does(
                {
                    "continuous": {
                        "affects": {"target": 0},
                        "modify": [{"add_defense": 2}],
                    }
                },
                targets=[{"objects": {"blocking": True}}],
            )
        ],
    ),
    card(
        "Hone",
        ["action"],
        cost="{0}",
        defense=2,
        pitch=3,
        abilities=[
            does(
                {"put_counters": {"what": {"target": 0}, "counter": "+1 power"}},
                targets=[{"objects": {"types": ["weapon"], "controller": "you"}}],
            ),
            kw("go again"),
        ],
    ),
    attack(
        "Glower",
        "{1}",
        3,
        1,
        {
            "kind": "triggered",
            "when": {"attacks": {"what": "this"}},
            "effects": [{"intimidate": {}}],
        },
    ),
    attack("Bull Rush", "{2}", 5, 1, kw("overpower")),
    attack("Lance Thrust", "{1}", 3, 1, kw("piercing", 1)),
    card(
        "Arcane Bolt",
        ["instant"],
        classes=("wizard",),
        cost="{1}",
        pitch=3,
        abilities=[
            does(
                {"damage": {"amount": 2, "to": {"target": 0}, "arcane": True}},
                targets=[{"players": True}],
            )
        ],
    ),
    attack(
        "Follow Through",
        "{0}",
        2,
        1,
        {
            "kind": "static",
            "condition": {"last_attack": {"names": ["Quick Jab"]}},
            "effect": {
                "continuous": {
                    "affects": "this",
                    "modify": [
                        {"add_power_toughness": [3, 0]},
                        {"gain": [kw("go again")]},
                    ],
                }
            },
        },
    ),
    attack("Sudden Strike", "{0}", 2, 1, kw("as an instant")),
    card(
        "Iron Club",
        ["weapon"],
        subtypes=["club", "1h"],
        power=2,
        abilities=[weapon_attack("{1}")],
    ),
    card(
        "Sword Drill",
        ["instant"],
        cost="{0}",
        pitch=3,
        abilities=[
            does(
                {"put_counters": {"what": {"target": 0}, "counter": "+1 power"}},
                targets=[{"objects": {"subtypes": ["sword"], "controller": "you"}}],
            )
        ],
    ),
    card("Cinder Shard", ["resource"], pitch=3),
    card(
        "Rally Banner",
        ["action"],
        subtypes=["aura"],
        cost="{0}",
        pitch=3,
        abilities=[
            {
                "kind": "static",
                "effect": {
                    "continuous": {
                        "affects": {"each": {"attacking": True, "controller": "you"}},
                        "modify": [{"add_power_toughness": [1, 0]}],
                    }
                },
            },
            kw("go again"),
        ],
    ),
    card(
        "Sift",
        ["action"],
        cost="{0}",
        defense=2,
        pitch=3,
        abilities=[does({"draw": {}}, {"discard": {"who": "you"}}), kw("go again")],
    ),
    card(
        "Scour",
        ["instant"],
        cost="{0}",
        pitch=3,
        abilities=[
            does(
                {"exile": {"what": {"target": 0}}},
                targets=[{"objects": {"zone": "graveyard"}}],
            )
        ],
    ),
    card(
        "Shatter",
        ["instant"],
        cost="{0}",
        pitch=3,
        abilities=[
            does(
                {"destroy": {"what": {"target": 0}}},
                targets=[{"objects": {"types": ["equipment"]}}],
            )
        ],
    ),
    card(
        "Seek the Edge",
        ["action"],
        cost="{0}",
        defense=2,
        pitch=3,
        abilities=[
            does({"search": {"filter": {"subtypes": ["attack"]}}}),
            kw("go again"),
        ],
    ),
    card(
        "Bulwark Sigil",
        ["action"],
        subtypes=["aura"],
        cost="{0}",
        pitch=3,
        abilities=[
            {
                "kind": "static",
                "effect": {
                    "replacement": {
                        "event": {"damage": {"to": "you"}},
                        "with": {"prevent": 1},
                    }
                },
            }
        ],
    ),
    card(
        "Lucky Charm",
        ["action"],
        subtypes=["item"],
        cost="{0}",
        defense=2,
        pitch=3,
        abilities=[kw("go again")],
    ),
    card(
        "Hunter's Mark",
        ["instant"],
        cost="{0}",
        pitch=3,
        abilities=[
            does(
                {"put_counters": {"what": {"target": 0}, "counter": "marked"}},
                targets=[{"objects": {"types": ["hero"]}}],
            )
        ],
    ),
    card(
        "Shieldbearer",
        ["action"],
        subtypes=["ally"],
        cost="{0}",
        pitch=3,
        power=2,
        life=3,
        abilities=[weapon_attack("{0}")],
    ),
    card(
        "Invoke Ember Drake",
        ["action"],
        classes=("light",),
        subtypes=["invocation"],
        cost="{1}",
        defense=2,
        pitch=3,
        abilities=[kw("go again")],
        back=values(
            card(
                "Ember Drake",
                ["action"],
                classes=("light",),
                subtypes=["ally", "dragon"],
                power=3,
                life=4,
                abilities=[weapon_attack("{0}")],
            )
        ),
    ),
    card(
        "Heave",
        ["action"],
        subtypes=["attack"],
        cost="{1}",
        power=4,
        defense=2,
        pitch=1,
        back=values(
            card(
                "Arc Jolt",
                ["instant"],
                classes=("wizard",),
                cost="{0}",
                abilities=[
                    does(
                        {"damage": {"amount": 1, "to": {"target": 0}, "arcane": True}},
                        targets=[{"players": True}],
                    )
                ],
            )
        ),
        back_kind="split",
    ),
    card(
        "Dawn's Vow",
        ["action"],
        cost="{0}",
        defense=2,
        pitch=2,
        abilities=[kw("legendary")],
    ),
    card(
        "Aria's Radiance",
        ["action"],
        classes=("light", "warrior"),
        cost="{0}",
        defense=2,
        pitch=1,
        abilities=[
            {"kind": "keyword", "keyword": "specialization", "filter": {"name": "Aria"}}
        ],
    ),
    card(
        "Dawn Ward",
        ["action"],
        subtypes=["aura"],
        cost="{0}",
        defense=2,
        pitch=3,
        abilities=[
            {
                "kind": "triggered",
                "when": {"begins": {"step": "start", "whose": "you"}},
                "effects": [{"gain_life": {"amount": 1}}],
            }
        ],
    ),
    card(
        "Crimson Edge",
        ["attack reaction"],
        cost="{0}",
        defense=2,
        pitch=1,
        abilities=[
            does(
                {
                    "continuous": {
                        "affects": {"target": 0},
                        "modify": [{"add_power_toughness": [2, 0]}],
                    }
                },
                targets=[{"objects": {**ATTACKING["objects"], "colours": ["red"]}}],
            )
        ],
    ),
    card(
        "Tithe",
        ["action"],
        cost="{0}",
        defense=2,
        pitch=3,
        abilities=[does({"pitch": {"count": 2}}), kw("go again")],
    ),
    attack("Chaos Courier", "{0}", 3, 1, traits=["Agents of Chaos"]),
    card(
        "Call the Agents",
        ["action"],
        cost="{0}",
        defense=2,
        pitch=3,
        abilities=[
            does({"search": {"filter": {"traits": ["Agents of Chaos"]}}}),
            kw("go again"),
        ],
    ),
    card(
        "Dawnblade Rite",
        ["action"],
        classes=("light", "warrior"),
        metatypes=["Aria"],
        cost="{0}",
        defense=2,
        pitch=2,
    ),
    card(
        "Sanctum of Dawn",
        ["macro"],
        abilities=[
            {
                "kind": "static",
                "effect": {
                    "replacement": {
                        "event": {"damage": {"to": "you"}},
                        "with": {"prevent": 1},
                    }
                },
            }
        ],
    ),
    card(
        "Raze",
        ["instant"],
        cost="{0}",
        pitch=3,
        abilities=[
            does(
                {"destroy": {"what": {"target": 0}}},
                targets=[{"objects": {"not_types": ["hero"]}}],
            )
        ],
    ),
    card(
        "Recall",
        ["instant"],
        cost="{0}",
        pitch=3,
        abilities=[
            does(
                {"return": {"what": {"target": 0}, "to": "hand"}},
                targets=[{"objects": {"not_types": ["hero"], "owner": "you"}}],
            )
        ],
    ),
    card(
        "Frostbite",
        ["action"],
        subtypes=["aura"],
        cost="{0}",
        pitch=3,
        abilities=[
            {
                "kind": "static",
                "effect": {
                    "continuous": {
                        "affects": {"each": {"attacking": True, "controller": "you"}},
                        "modify": [{"cant_gain": ["go again"]}],
                    }
                },
            }
        ],
    ),
    card(
        "Sap",
        ["instant"],
        cost="{0}",
        pitch=3,
        abilities=[
            does(
                {
                    "continuous": {
                        "affects": {"target": 0},
                        "modify": [{"lose": ["go again"]}],
                    }
                },
                targets=[{"objects": {"attacking": True}}],
            )
        ],
    ),
    card(
        "Leaden Weight",
        ["instant"],
        cost="{0}",
        pitch=3,
        abilities=[
            does(
                {
                    "continuous": {
                        "affects": {"target": 0},
                        "modify": [{"set_power_toughness": [1, 0]}],
                    }
                },
                targets=[{"objects": {"attacking": True}}],
            )
        ],
    ),
    card(
        "Searing Brand",
        ["action"],
        subtypes=["aura"],
        cost="{0}",
        pitch=3,
        abilities=[
            {
                "kind": "static",
                "effect": {
                    "replacement": {
                        "event": {
                            "damage": {
                                "source": {"controller": "you"},
                                "to": "opponents",
                            }
                        },
                        "with": {"times": 2},
                    }
                },
            }
        ],
    ),
    card(
        "Dampening Ward",
        ["action"],
        subtypes=["aura"],
        cost="{0}",
        pitch=3,
        abilities=[
            {
                "kind": "static",
                "effect": {
                    "replacement": {
                        "event": {"damage": {"to": "you"}},
                        "with": {"plus": -1},
                    }
                },
            }
        ],
    ),
]


def seat(hero="aria-edge-of-dawn", **zones):
    """Make a player's side: the hero, and the cards in each zone."""
    return {"hero": hero, **zones}


def play(player, name, *choose, back=False):
    """Have a player play a card from hand or arsenal.

    With `back`, the player plays a split-card's second side.
    """
    step = {"player": player, "card": name}
    if back:
        step["back"] = True
    if choose:
        step["choose"] = list(choose)
    return {"play": step}


def activate(player, name, *choose):
    """Have a player activate a permanent's ability, answering the questions it puts."""
    step = {"player": player, "card": name}
    if choose:
        step["choose"] = list(choose)
    return {"activate": step}


def passes(*choose, times=1):
    """Have every player pass in a row, as often as said."""
    step = {}
    if times != 1:
        step["times"] = times
    if choose:
        step["choose"] = list(choose)
    return {"pass": step}


def end_turn(*choose):
    """End the action phase, every player passing, and play the end phase."""
    return {"end_turn": {"choose": list(choose)} if choose else {}}


def expect(**what):
    """State what the game must be."""
    return {"expect": what}


def can(player, name, back=False):
    """Name a card a player may, or may not, play.

    With `back`, name a split-card's second side.
    """
    if back:
        return {"player": player, "play": name, "back": True}
    return {"player": player, "play": name}


def scenario(name, rules, about, players, steps, step=None, active=0):
    """Make a scenario: its rules, what it shows, the players' sides, and its steps.

    The turn is player 0's unless `active` names another.
    """
    setup = {"players": players}
    if step:
        setup = {"step": step, "players": players}
    if active:
        setup = {"active": active, **setup}
    return {
        "name": name,
        "rules": rules,
        "about": about,
        "setup": setup,
        "steps": steps,
    }


def deck(code, hero, cards, *problems, legends=None):
    """Check a deck of `(card, copies)` for a format; expect exactly these problems.

    With `legends`, the deck is checked against those heroes' Living Legend points in
    place of the points the engine was built with.
    """
    listed = [{"card": name, "copies": copies} for name, copies in cards if copies]
    check = {
        "format": code,
        "hero": hero,
        "arena": ["training-blade", "plated-gauntlet"],
        "cards": listed,
    }
    if problems:
        check["problems"] = list(problems)
    if legends is not None:
        check["legends"] = legends
    return {"deck": check}


def legend(hero, points, young=False, weapons=()):
    """Give a hero, by its name as printed, its Living Legend points."""
    found = {"hero": hero, "points": points}
    if young:
        found["young"] = True
    if weapons:
        found["weapons"] = list(weapons)
    return found


RED, YELLOW, BLUE = "ember-strike-red", "ember-strike-yellow", "ember-strike-blue"
ARIA = "Aria, Edge of Dawn"
ARIA_RETIRED = legend(ARIA, 1000)
RECRUIT_RETIRED = legend("Brisk Recruit", 500, young=True)
PITCH_BLUE = {"pitch": BLUE}
# From an attack played until its Resolution Step: the Attack, Defend, Reaction, Damage,
# and Resolution Steps each begin in turn.
TO_RESOLUTION = 5
# Twenty cards a light warrior may play, none of them legendary or specialized.
POOL = [
    RED,
    YELLOW,
    BLUE,
    "gilded-wing-yellow",
    "overreach-blue",
    "quick-jab-red",
    "heavy-blow-red",
    "steady-guard-blue",
    "sharpen-yellow",
    "second-wind-blue",
    "flick-blue",
    "twin-flare-blue",
    "kindle-yellow",
    "hone-blue",
    "glower-red",
    "bull-rush-red",
    "lance-thrust-red",
    "follow-through-red",
    "sudden-strike-red",
    "dawn-ward-blue",
]


def pool(copies, *instead):
    """List the pool, each card `copies` times, but for the pairs in `instead`.

    Those `(card, copies)` pairs come first.
    """
    changed = dict(instead)
    return [
        *instead,
        *[(name, changed.get(name, copies)) for name in POOL if name not in changed],
    ]


SCENARIOS = [
    scenario(
        "fab-start-of-game",
        [
            "4.1.2",
            "4.1.5",
            "4.1.8",
            "4.1.10",
            "2.4.1",
            "2.5.1",
            "3.11.4",
            "4.0.1",
            "1.3.2a",
            "1.3.2d",
            "3.7.6",
            "8.1.5a",
            "3.1.1",
        ],
        "Each hero and its weapons and equipment start in the arena, each player's "
        "life is the hero's, and each player draws up to the hero's intellect: four "
        "cards of six, and four of five.",
        [
            seat(
                arena=["plated-gauntlet", "steel-saber"],
                deck=[RED, RED, YELLOW, YELLOW, BLUE, BLUE],
            ),
            seat(deck=[RED, RED, YELLOW, BLUE, BLUE]),
        ],
        [
            {"start": {}},
            expect(
                hand=[4, 4],
                deck=[2, 1],
                life=[40, 40],
                zones=[
                    {"card": "plated-gauntlet", "zone": "arena"},
                    {"card": "steel-saber", "zone": "arena"},
                ],
            ),
        ],
        step="start",
    ),
    scenario(
        "fab-the-start-phase",
        [
            "4.2.1",
            "4.2.2",
            "4.2.3",
            "4.0.3a",
            "4.0.3b",
            "6.6.4",
            "6.6.5",
            "6.6.6",
            "8.5.7",
            "8.5.7a",
        ],
        "What triggers at the start of a turn resolves in the Start Phase, with no "
        "player getting priority, and then the action phase begins: an aura that gains "
        "its controller 1 life at the start of their turn does so on their turn and "
        "not on the other player's.",
        [seat(arena=["dawn-ward-blue"]), seat()],
        [
            end_turn(),
            {"turns": {"count": 1}},
            expect(life=[40, 40]),
            {"turns": {"count": 1}},
            expect(life=[41, 40]),
        ],
    ),
    scenario(
        "fab-an-action-costs-an-action-point",
        ["4.3.2", "8.1.1c", "5.1.6b", "1.13.2", "1.13.3"],
        "The turn-player has one action point. Playing a non-attack action spends it, "
        "and with none left a second action cannot be played, though the resource "
        "points left over from the pitch would pay for it.",
        [seat(hand=["gilded-wing-yellow", "gilded-wing-yellow", BLUE]), seat()],
        [
            expect(actions=[1, 0], can=[can(0, "gilded-wing-yellow")]),
            play(0, "gilded-wing-yellow", PITCH_BLUE),
            passes(),
            expect(
                actions=[0, 0], resources=[2, 0], cannot=[can(0, "gilded-wing-yellow")]
            ),
        ],
    ),
    scenario(
        "fab-pitching-pays-a-cost",
        ["1.14.2d", "1.14.3", "1.13.3a", "2.8.1", "3.14.1", "5.1.7", "2.2.1", "2.2.2"],
        "A card that costs 1 is paid for by pitching a card worth 3 from hand: the "
        "pitched card goes to the pitch zone, and the 2 resource points left over stay "
        "with the player.",
        [seat(hand=[RED, BLUE]), seat()],
        [
            play(0, RED),
            expect(
                pitch=[1, 0],
                resources=[2, 0],
                hand=[0, 0],
                zones=[{"card": BLUE, "zone": "pitch"}],
            ),
        ],
    ),
    scenario(
        "fab-a-card-cannot-pay-for-itself",
        ["1.14.2b", "5.1.7a", "5.1.2"],
        "A card is on the stack while its cost is paid, so as the only card in hand it "
        "cannot be pitched to pay for itself, and it cannot be played.",
        [seat(hand=[BLUE]), seat()],
        [expect(cannot=[can(0, BLUE)])],
    ),
    scenario(
        "fab-nothing-is-pitched-that-is-not-needed",
        ["1.14.3b", "1.14.2d"],
        "A player with a resource point left over pays a cost of 1 with it, and "
        "pitches nothing.",
        [seat(hand=[RED, BLUE], resources=1), seat()],
        [play(0, RED), expect(pitch=[0, 0], resources=[0, 0], hand=[1, 0])],
    ),
    scenario(
        "fab-the-end-phase",
        ["4.4.3c", "4.4.3d", "4.4.3e", "4.4.3f", "4.4.4", "4.3.4", "8.5.15", "8.5.6"],
        "When every player passes with the stack empty and the chain closed, the "
        "action phase ends. The pitched card goes to the bottom of its owner's deck, "
        "every action and resource point is lost, and the turn-player draws up to the "
        "hero's intellect; on the first turn every player does.",
        [
            seat(
                hand=["gilded-wing-yellow", BLUE, RED],
                deck=[YELLOW, YELLOW, YELLOW, YELLOW],
            ),
            seat(deck=[RED, RED, RED, RED]),
        ],
        [
            play(0, "gilded-wing-yellow", PITCH_BLUE),
            passes(),
            end_turn(),
            expect(
                pitch=[0, 0],
                resources=[0, 0],
                actions=[0, 0],
                hand=[4, 4],
                deck=[2, 0],
                zones=[{"card": BLUE, "zone": "deck"}],
            ),
        ],
    ),
    scenario(
        "fab-a-chain-link-from-attack-to-close",
        [
            "7.0.2a",
            "7.1.2a",
            "7.2.2a",
            "7.3.2a",
            "7.3.2d",
            "7.5.2",
            "2.3.1",
            "2.9.1",
            "7.7.5",
            "7.7.6",
            "8.1.4b",
            "8.2.3b",
            "3.6.4",
            "1.6.1",
            "1.6.2a",
            "3.8.1",
            "3.8.2",
            "1.12.4a",
            "1.12.4d",
        ],
        "An attack goes to the combat chain once every player passes. The defending "
        "hero's player defends with a card from hand and an equipment; the attack's 4 "
        "power against 3 defense hits for 1. When the chain closes the equipment stays "
        "in the arena and the cards go to their owners' graveyards.",
        [seat(hand=[RED, BLUE]), seat(hand=[YELLOW], arena=["plated-gauntlet"])],
        [
            play(0, RED),
            expect(stack=[RED], step="action"),
            passes(),
            expect(stack=[], chain=[RED], step="attack"),
            passes({"defend": YELLOW}, {"defend": "plated-gauntlet"}),
            expect(step="defend", defending=["plated-gauntlet", YELLOW]),
            passes(times=2),
            expect(step="damage", life=[40, 39]),
            passes(times=2),
            expect(
                step="action",
                chain=[],
                graveyard=[1, 1],
                zones=[
                    {"card": "plated-gauntlet", "zone": "arena"},
                    {"card": YELLOW, "zone": "graveyard"},
                ],
            ),
        ],
    ),
    scenario(
        "fab-go-again-on-an-attack",
        ["8.3.5b", "7.6.2", "7.6.3a", "7.0.1a", "8.1.1b", "7.0.3a"],
        "An attack with go again gives its player an action point as its Resolution "
        "Step begins. Then another attack may be played and the chain goes on, but a "
        "non-attack action may not be played while the chain is open.",
        [seat(hand=["quick-jab-red", RED, BLUE, "gilded-wing-yellow"]), seat()],
        [
            play(0, "quick-jab-red"),
            passes(times=TO_RESOLUTION),
            expect(
                step="resolution",
                actions=[1, 0],
                life=[40, 37],
                can=[can(0, RED)],
                cannot=[can(0, "gilded-wing-yellow")],
            ),
            play(0, RED, PITCH_BLUE),
            passes(),
            expect(chain=["quick-jab-red", RED], step="attack"),
            passes(times=TO_RESOLUTION - 1),
            expect(step="resolution", actions=[0, 0], life=[40, 33]),
            passes(),
            expect(step="action", chain=[], graveyard=[2, 0]),
        ],
    ),
    scenario(
        "fab-go-again-on-an-action",
        ["8.3.5a", "5.3.5", "1.13.2a", "8.5.7"],
        "A non-attack action with go again gives its player an action point after its "
        "other effects, so a second action may be played.",
        [seat(hand=["second-wind-blue", "gilded-wing-yellow", BLUE]), seat()],
        [
            play(0, "second-wind-blue"),
            expect(actions=[0, 0]),
            passes(),
            expect(actions=[1, 0], life=[41, 40], can=[can(0, "gilded-wing-yellow")]),
        ],
    ),
    scenario(
        "fab-a-defense-reaction",
        ["7.4.2b", "7.4.2d", "8.1.3a", "8.1.3b", "7.0.5a", "7.0.5e"],
        "A defense reaction is played only in the Reaction Step, by the player whose "
        "hero is attacked, and as it resolves it becomes a defending card: 3 defense "
        "against 4 power lets 1 through.",
        [seat(hand=[RED, BLUE]), seat(hand=["steady-guard-blue"])],
        [
            play(0, RED),
            passes(),
            expect(step="attack", cannot=[can(1, "steady-guard-blue")]),
            passes(times=2),
            expect(step="reaction", can=[can(1, "steady-guard-blue")]),
            play(1, "steady-guard-blue"),
            expect(stack=["steady-guard-blue"]),
            passes(),
            expect(defending=["steady-guard-blue"], stack=[]),
            passes(),
            expect(step="damage", life=[40, 39]),
        ],
    ),
    scenario(
        "fab-an-attack-reaction",
        ["7.4.2a", "8.1.2a", "8.1.2b", "6.2.1", "2.9.3", "8.5.8"],
        "An attack reaction is played only in the Reaction Step, by the player who "
        "controls the attack: it gives the attack 2 more power and is cleared as it "
        "resolves, and the attack hits for 6.",
        [seat(hand=[RED, BLUE, "sharpen-yellow"]), seat()],
        [
            play(0, RED),
            passes(),
            expect(cannot=[can(0, "sharpen-yellow")]),
            passes(times=2),
            expect(step="reaction", can=[can(0, "sharpen-yellow")]),
            play(0, "sharpen-yellow"),
            passes(),
            expect(graveyard=[1, 0]),
            passes(),
            expect(step="damage", life=[40, 34]),
        ],
    ),
    scenario(
        "fab-dominate",
        ["8.3.4", "8.3.4a", "8.3.4b", "7.4.2c", "7.3.2b", "1.0.2"],
        "An attack with dominate is defended by at most one card from hand: an "
        "equipment may join it, but no defense reaction may be played. 6 power against "
        "3 defense hits for 3.",
        [
            seat(hand=["heavy-blow-red", BLUE]),
            seat(hand=[RED, YELLOW, "steady-guard-blue"], arena=["plated-gauntlet"]),
        ],
        [
            play(0, "heavy-blow-red"),
            passes(),
            passes({"defend": RED}, {"defend": "plated-gauntlet"}),
            expect(defending=["plated-gauntlet", RED]),
            passes(),
            expect(step="reaction", cannot=[can(1, "steady-guard-blue")]),
            passes(),
            expect(life=[40, 37], hand=[0, 2]),
        ],
    ),
    scenario(
        "fab-an-instant-at-any-priority",
        ["8.1.6a", "1.11.4a", "1.11.3", "8.1.1a", "1.8.5"],
        "A player who is not the turn-player may play an instant whenever they have "
        "priority, here in the Attack Step, but not an action.",
        [seat(hand=[RED, BLUE]), seat(hand=["flick-blue", BLUE])],
        [
            play(0, RED),
            passes(),
            expect(step="attack", can=[can(1, "flick-blue")], cannot=[can(1, BLUE)]),
            play(1, "flick-blue", {"target": "player 0"}),
            passes(),
            expect(life=[39, 40], step="attack"),
        ],
    ),
    scenario(
        "fab-a-weapon-attacks-once-a-turn",
        [
            "8.3.1",
            "8.3.1a",
            "7.2.2b",
            "5.2.1a",
            "8.1.9",
            "1.4.3",
            "1.2.1",
            "1.6.2b",
            "1.7.3a",
            "2.2.3",
        ],
        "A weapon's attack ability is an attack of its own: as it resolves the weapon "
        "becomes the attack of a chain link, and stays in the arena when the chain "
        "closes. Its ability may be activated once a turn, even with an action point "
        "and resources to spare.",
        [seat(arena=["training-blade"], hand=[BLUE], actions=2), seat()],
        [
            activate(0, "training-blade"),
            expect(stack=["ability of Training Blade"]),
            passes(),
            expect(chain=["training-blade"], step="attack"),
            passes(times=TO_RESOLUTION),
            expect(step="action", life=[40, 39], actions=[1, 0], resources=[2, 0]),
            expect(
                zones=[{"card": "training-blade", "zone": "arena"}],
                cannot=[{"player": 0, "activate": "training-blade"}],
            ),
        ],
    ),
    scenario(
        "fab-a-card-into-the-arsenal",
        ["4.4.3b", "3.3.1", "3.3.2"],
        "At the end of the turn the turn-player puts a card from hand into the empty "
        "arsenal, face down.",
        [seat(hand=[RED, YELLOW], deck=[BLUE, BLUE, BLUE, BLUE]), seat()],
        [
            end_turn({"arsenal": RED}),
            expect(
                arsenal=[1, 0], hand=[4, 0], zones=[{"card": RED, "zone": "arsenal"}]
            ),
        ],
    ),
    scenario(
        "fab-playing-from-the-arsenal",
        ["3.3.4", "5.1.1a"],
        "A card in the arsenal may be played as a card in hand may.",
        [seat(arsenal=[RED], hand=[BLUE]), seat()],
        [expect(can=[can(0, RED)]), play(0, RED), expect(arsenal=[0, 0], stack=[RED])],
    ),
    scenario(
        "fab-a-hero-with-no-life-loses",
        ["4.5.3a", "4.5.2a", "1.10.2a", "2.5.3e", "2.5.3f", "4.0.1"],
        "A hit for more than the hero's life leaves it at 0, never below, and its "
        "player loses as a game state action, so the other player wins.",
        [seat(hand=[RED, BLUE]), seat(life=3)],
        [play(0, RED), passes(times=4), expect(life=[40, 0], lost=[1])],
    ),
    scenario(
        "fab-both-heroes-at-zero-draw",
        ["4.5.4a"],
        "When the last two heroes' lives reach 0 at once, the game is a draw.",
        [seat(hand=["twin-flare-blue", BLUE], life=1), seat(life=1)],
        [
            play(0, "twin-flare-blue"),
            passes(),
            expect(life=[0, 0], drawn=True, lost=[]),
        ],
    ),
    scenario(
        "fab-blade-break",
        ["8.3.3", "7.7.3", "7.7.5"],
        "An equipment with blade break that defended is destroyed when the combat "
        "chain closes; one without blade break goes back to its zone.",
        [seat(hand=[RED, BLUE]), seat(arena=["brittle-helm", "plated-gauntlet"])],
        [
            play(0, RED),
            passes(),
            passes({"defend": "brittle-helm"}, {"defend": "plated-gauntlet"}),
            passes(times=4),
            expect(
                step="action",
                life=[40, 39],
                zones=[
                    {"card": "brittle-helm", "zone": "graveyard"},
                    {"card": "plated-gauntlet", "zone": "arena"},
                ],
            ),
        ],
    ),
    scenario(
        "fab-battleworn-and-temper",
        ["8.3.2", "8.3.10"],
        "When the combat chain closes, an equipment with battleworn or temper that "
        "defended gets a -1 defense counter, and one with temper that has no defense "
        "left is destroyed.",
        [seat(hand=[RED, BLUE]), seat(arena=["worn-vambrace", "tempered-greaves"])],
        [
            play(0, RED),
            passes(),
            passes({"defend": "worn-vambrace"}, {"defend": "tempered-greaves"}),
            passes(times=4),
            expect(
                step="action",
                life=[40, 39],
                zones=[
                    {
                        "card": "worn-vambrace",
                        "zone": "arena",
                        "counters": {"-1 defense": 1},
                    },
                    {"card": "tempered-greaves", "zone": "graveyard"},
                ],
            ),
        ],
    ),
    scenario(
        "fab-a-token-aura",
        ["8.1.8", "8.2.4a", "8.5.2", "3.0.5a", "3.1.2", "3.13.1", "3.13.2"],
        "An action makes a Spark token, an aura, which stays in the arena as a "
        "permanent; the action's go again gives back the action point.",
        [seat(hand=["kindle-yellow"]), seat()],
        [
            play(0, "kindle-yellow"),
            passes(),
            expect(actions=[1, 0], zones=[{"card": "spark", "zone": "arena"}]),
        ],
    ),
    scenario(
        "fab-equipment-zones",
        [
            "4.1.4a",
            "3.0.2",
            "3.2.2",
            "3.5.2",
            "3.10.2",
            "3.12.2",
            "3.16.2a",
            "8.5.41c",
            "3.1.1",
        ],
        "A player starts the game with at most one equipment in each of the head, "
        "chest, arms, and legs zones and two weapon zones' worth of weapons, a "
        "two-handed weapon filling both: a second head equipment, and a two-handed "
        "weapon once both weapon zones are full, stay out of the arena.",
        [
            seat(
                hero="brisk-recruit",
                arena=[
                    "brittle-helm",
                    "brittle-helm",
                    "plated-gauntlet",
                    "stout-cuirass",
                    "quick-greaves",
                    "training-blade",
                    "steel-saber",
                    "great-maul",
                ],
            ),
            seat(arena=["great-maul", "training-blade"]),
        ],
        [
            expect(
                arena=[7, 2],
                zones=[
                    {"card": "stout-cuirass", "zone": "arena"},
                    {"card": "quick-greaves", "zone": "arena"},
                    {"card": "great-maul", "zone": "arena"},
                ],
            )
        ],
    ),
    scenario(
        "fab-modified-defense",
        ["2.3.3", "2.3.1", "6.2.1", "8.5.8"],
        "An effect that gives the defending card +2 defense, its only target, raises "
        "what it adds to the chain link: the yellow Ember Strike defends for 4 against "
        "4 power, and no damage is dealt.",
        [seat(hand=[RED, BLUE]), seat(hand=[YELLOW, "brace-blue"])],
        [
            play(0, RED),
            passes(),
            passes({"defend": YELLOW}),
            passes(),
            expect(step="reaction"),
            play(1, "brace-blue"),
            passes(times=2),
            expect(step="damage", life=[40, 40]),
        ],
    ),
    scenario(
        "fab-a-counter-changes-power",
        ["1.15.1", "1.15.2a", "8.5.3"],
        "A +1 power counter on a weapon adds to its power: the Training Blade attacks "
        "for 2.",
        [seat(arena=["training-blade"], hand=["hone-blue", BLUE]), seat()],
        [
            play(0, "hone-blue"),
            passes(),
            activate(0, "training-blade"),
            passes(times=TO_RESOLUTION + 1),
            expect(life=[40, 38]),
        ],
    ),
    scenario(
        "fab-intimidate",
        ["8.5.10", "8.5.10a", "4.4.2", "3.4.1", "6.6.5", "6.6.6"],
        "An attack that intimidates as it attacks has the defending hero's player "
        "banish a card from hand at random, face down, so it cannot defend; it returns "
        "to that hand as the end phase begins.",
        [
            seat(hand=["glower-red", BLUE], deck=[RED, RED, RED, RED]),
            seat(hand=[YELLOW]),
        ],
        [
            play(0, "glower-red"),
            passes(),
            expect(step="attack", stack=["ability of Glower"]),
            passes(),
            expect(hand=[0, 0], zones=[{"card": YELLOW, "zone": "banished"}]),
            passes(times=TO_RESOLUTION),
            expect(life=[40, 37]),
            end_turn(),
            expect(hand=[4, 1], zones=[{"card": YELLOW, "zone": "hand"}]),
        ],
    ),
    scenario(
        "fab-overpower",
        ["8.3.22", "8.3.22a"],
        "An attack with overpower is defended by at most one action card: a second "
        "Ember Strike may not join the first, but an equipment may, and so may a "
        "defense reaction, which is not an action card.",
        [
            seat(hand=["bull-rush-red", BLUE]),
            seat(hand=[RED, YELLOW, "steady-guard-blue"], arena=["plated-gauntlet"]),
        ],
        [
            play(0, "bull-rush-red"),
            passes(),
            passes({"defend": RED}, {"defend": "plated-gauntlet"}),
            expect(defending=["plated-gauntlet", RED], hand=[0, 2]),
            passes(),
            expect(step="reaction", can=[can(1, "steady-guard-blue")]),
            play(1, "steady-guard-blue"),
            passes(times=2),
            expect(step="damage", life=[40, 40]),
        ],
    ),
    scenario(
        "fab-piercing",
        ["8.3.23"],
        "An attack with piercing 1 that an equipment defends gets +1 power: 4 against "
        "the gauntlet's 1 hits for 3.",
        [seat(hand=["lance-thrust-red", BLUE]), seat(arena=["plated-gauntlet"])],
        [
            play(0, "lance-thrust-red"),
            passes(),
            passes({"defend": "plated-gauntlet"}),
            passes(times=2),
            expect(step="damage", life=[40, 37]),
        ],
    ),
    scenario(
        "fab-arcane-barrier",
        ["8.3.8"],
        "A hero with arcane barrier 1 who would be dealt 2 arcane damage may pay 1 to "
        "prevent 1 of it, pitching their only card to pay.",
        [
            seat(hand=["arcane-bolt-blue", BLUE]),
            seat(arena=["stout-cuirass"], hand=[BLUE]),
        ],
        [
            play(0, "arcane-bolt-blue", {"target": "player 1"}),
            passes({"yes": {}}),
            expect(life=[40, 39], pitch=[1, 1]),
        ],
    ),
    scenario(
        "fab-combo",
        ["8.4.1", "1.2.2b", "1.8.4", "2.7.1", "2.7.5", "2.12.3", "2.12.3a", "2.12.3b"],
        "An attack whose combo names the last attack this combat chain gets what the "
        "combo gives: after Quick Jab, Follow Through has 5 power and go again.",
        [seat(hand=["quick-jab-red", "follow-through-red"]), seat()],
        [
            play(0, "quick-jab-red"),
            passes(times=TO_RESOLUTION),
            play(0, "follow-through-red"),
            passes(times=TO_RESOLUTION),
            expect(step="resolution", life=[40, 32], actions=[1, 0]),
        ],
    ),
    scenario(
        "fab-an-attack-played-as-an-instant",
        ["8.1.1d", "5.1.6b", "7.0.1a", "5.3.1a", "3.15.7", "7.6.3b", "1.0.1a"],
        "An attack that may be played as an instant is played in the Reaction Step for "
        "no action point. It waits in the queue until the active chain link resolves, "
        "and then becomes the next chain link.",
        [seat(hand=[RED, BLUE, "sudden-strike-red"]), seat()],
        [
            play(0, RED),
            passes(times=3),
            expect(step="reaction", actions=[0, 0], can=[can(0, "sudden-strike-red")]),
            play(0, "sudden-strike-red"),
            passes(),
            expect(step="reaction", stack=[], chain=[RED], actions=[0, 0]),
            passes(times=2),
            expect(step="resolution", life=[40, 36]),
            passes(),
            expect(step="attack", chain=[RED, "sudden-strike-red"]),
            passes(times=TO_RESOLUTION - 1),
            expect(life=[40, 34]),
        ],
    ),
    scenario(
        "fab-three-players",
        ["1.4.5", "1.1.5", "4.5.1a", "4.5.2a", "4.5.3a"],
        "With three players an attack's player chooses which opponent's hero it "
        "attacks. A player whose hero's life is gone loses, and the game goes on "
        "between the other two.",
        [seat(hand=[RED, BLUE]), seat(), seat(life=3)],
        [
            play(0, RED),
            passes({"attack": "player 2"}),
            expect(step="attack"),
            passes(times=4),
            expect(life=[40, 40, 0], lost=[2], drawn=False),
        ],
    ),
    scenario(
        "fab-a-resource-card",
        ["8.1.7", "8.1.7a", "1.3.2c", "2.15.1", "2.15.6"],
        "A resource card is a deck-card that cannot be played, but it may be pitched: "
        "it pays for the red Ember Strike and leaves 2 resource points.",
        [seat(hand=["cinder-shard-blue", RED]), seat()],
        [
            expect(cannot=[can(0, "cinder-shard-blue")]),
            play(0, RED),
            expect(
                resources=[2, 0], zones=[{"card": "cinder-shard-blue", "zone": "pitch"}]
            ),
        ],
    ),
    scenario(
        "fab-a-subtype-read-by-an-effect",
        ["2.10.1", "2.10.3", "2.10.6b", "1.2.2c", "1.8.5d"],
        "An effect that targets a sword its player controls reads the subtype: of a "
        "club and a sword in the arena only the sword can be its target, and it gets "
        "the +1 power counter.",
        [
            seat(arena=["iron-club", "training-blade"], hand=["sword-drill-blue"]),
            seat(),
        ],
        [
            play(0, "sword-drill-blue"),
            passes(),
            expect(
                zones=[
                    {
                        "card": "training-blade",
                        "zone": "arena",
                        "counters": {"+1 power": 1},
                    },
                    {"card": "iron-club", "zone": "arena", "counters": {}},
                ]
            ),
        ],
    ),
    scenario(
        "fab-a-static-ability",
        ["5.4.1", "5.4.2", "6.2.3", "6.2.3a", "1.7.3c", "1.7.4", "1.7.4h"],
        "An aura whose static ability gives the attacks its player controls +1 power "
        "works once it is in the arena: the red Ember Strike then hits for 5.",
        [seat(hand=["rally-banner-blue", RED, BLUE]), seat()],
        [
            play(0, "rally-banner-blue"),
            passes(),
            expect(
                actions=[1, 0], zones=[{"card": "rally-banner-blue", "zone": "arena"}]
            ),
            play(0, RED),
            passes(times=TO_RESOLUTION),
            expect(life=[40, 35]),
        ],
    ),
    scenario(
        "fab-discrete-effects-in-order",
        [
            "6.1.1",
            "6.1.2",
            "8.5.5",
            "8.5.6",
            "1.9.1",
            "3.7.1",
            "3.9.1",
            "3.9.2",
            "3.8.2",
        ],
        "An action that draws a card and then discards one makes its two events one "
        "after the other, so the card it draws is in hand to be discarded.",
        [seat(hand=["sift-blue"], deck=[YELLOW, RED]), seat()],
        [
            play(0, "sift-blue"),
            passes(),
            expect(
                hand=[0, 0],
                deck=[1, 0],
                graveyard=[2, 0],
                zones=[{"card": YELLOW, "zone": "graveyard"}],
            ),
        ],
    ),
    scenario(
        "fab-banish",
        ["8.5.1", "3.4.1", "3.4.2", "1.8.5a"],
        "An instant that banishes a card in a graveyard moves it to its owner's "
        "banished zone.",
        [seat(hand=["scour-blue"]), seat(graveyard=[RED])],
        [
            play(0, "scour-blue"),
            passes(),
            expect(graveyard=[1, 0], zones=[{"card": RED, "zone": "banished"}]),
        ],
    ),
    scenario(
        "fab-destroy",
        ["8.5.4", "3.8.2"],
        "An instant that destroys an equipment puts it into its owner's graveyard.",
        [seat(hand=["shatter-blue"]), seat(arena=["plated-gauntlet"])],
        [
            play(0, "shatter-blue"),
            passes(),
            expect(
                arena=[1, 1],
                graveyard=[1, 1],
                zones=[{"card": "plated-gauntlet", "zone": "graveyard"}],
            ),
        ],
    ),
    scenario(
        "fab-search-and-shuffle",
        ["8.5.19", "8.5.19b", "8.5.15", "8.5.20", "3.7.4", "3.7.5"],
        "An action that searches the deck for an attack card puts the one chosen into "
        "its player's hand and shuffles the deck: the card that was on top is no "
        "longer.",
        [
            seat(
                hand=["seek-the-edge-blue"],
                deck=[
                    "flick-blue",
                    "second-wind-blue",
                    RED,
                    "steady-guard-blue",
                    "kindle-yellow",
                ],
            ),
            seat(),
        ],
        [
            play(0, "seek-the-edge-blue"),
            passes({"choose": RED}),
            expect(
                hand=[1, 0],
                deck=[4, 0],
                zones=[{"card": RED, "zone": "hand"}],
                top=["second-wind-blue", None],
            ),
        ],
    ),
    scenario(
        "fab-a-replacement-effect",
        ["6.4.1", "6.4.2", "6.4.10", "6.4.10a", "6.4.10i", "7.5.5b"],
        "An aura that prevents 1 of the damage each time its player would be dealt "
        "damage replaces the hit of the red Ember Strike with one of 3, which is still "
        "a hit.",
        [seat(hand=[RED, BLUE]), seat(arena=["bulwark-sigil-blue"])],
        [play(0, RED), passes(times=4), expect(step="damage", life=[40, 37])],
    ),
    scenario(
        "fab-an-item",
        ["8.2.5", "8.2.5a", "8.2.5b", "2.10.6a", "3.13.2"],
        "An item that resolves enters the arena as a permanent. One that defends from "
        "a hand never becomes a permanent, and goes to the graveyard when the combat "
        "chain closes.",
        [seat(hand=["lucky-charm-blue", RED, BLUE]), seat(hand=["lucky-charm-blue"])],
        [
            play(0, "lucky-charm-blue"),
            passes(),
            expect(arena=[2, 1], actions=[1, 0]),
            play(0, RED),
            passes(),
            passes({"defend": "lucky-charm-blue"}),
            passes(times=4),
            expect(
                step="action",
                life=[40, 38],
                arena=[2, 1],
                graveyard=[1, 1],
                zones=[
                    {"card": "lucky-charm-blue", "zone": "arena"},
                    {"card": "lucky-charm-blue", "zone": "graveyard"},
                ],
            ),
        ],
    ),
    scenario(
        "fab-legendary-and-specialization",
        ["8.3.6", "8.3.7", "5.4.3", "2.7.3"],
        "A Classic Constructed deck may hold one copy of a legendary card, not two. A "
        "card with Aria's specialization may be in a deck for Aria, Edge of Dawn, "
        "whose moniker is Aria, and not in one for another hero.",
        [seat(), seat()],
        [
            deck(
                "cc", "aria-edge-of-dawn", pool(3, ("dawn-s-vow-yellow", 1), (RED, 2))
            ),
            deck(
                "cc",
                "aria-edge-of-dawn",
                pool(3, ("dawn-s-vow-yellow", 2), (RED, 1)),
                "fab.copies",
            ),
            deck(
                "cc", "aria-edge-of-dawn", pool(3, ("aria-s-radiance-red", 1), (RED, 2))
            ),
            deck(
                "blitz",
                "brisk-recruit",
                pool(2, ("aria-s-radiance-red", 1), (RED, 1)),
                "fab.not_specialized",
            ),
        ],
    ),
    scenario(
        "fab-a-deck-of-the-hero-s-cards",
        [
            "1.1.3",
            "1.3.2d",
            "1.3.4",
            "2.7.1",
            "2.11.1",
            "2.11.3",
            "2.14.1",
            "2.14.1a",
            "2.15.1",
            "8.1.5b",
        ],
        "A deck holds only cards whose supertypes are among the hero's, a generic card "
        "having none; no equipment and no hero; and copies counted by name and pitch, "
        "so two of each Ember Strike are legal in Blitz and a third red one is not.",
        [seat(), seat()],
        [
            deck("blitz", "brisk-recruit", pool(2)),
            deck(
                "blitz",
                "brisk-recruit",
                pool(2, ("scholar-s-rite-blue", 1), (RED, 1)),
                "fab.not_hero_card",
            ),
            deck(
                "blitz",
                "brisk-recruit",
                pool(2, ("plated-gauntlet", 1), (RED, 1)),
                "fab.arena_in_deck",
            ),
            deck(
                "blitz",
                "brisk-recruit",
                pool(2, ("aria-edge-of-dawn", 1), (RED, 1)),
                "fab.arena_in_deck",
            ),
            deck("blitz", "brisk-recruit", pool(2, (RED, 3), (BLUE, 1)), "fab.copies"),
        ],
    ),
    scenario(
        "fab-an-ally-is-attacked",
        [
            "8.2.8",
            "8.2.8a",
            "8.2.8d",
            "8.2.8e",
            "1.4.5",
            "1.4.5a",
            "2.5.1a",
            "2.5.3f",
            "7.5.2",
        ],
        "An ally is attackable. Its player defends with no card and plays no defense "
        "reaction, the red Ember Strike deals its 4 damage to the ally and none to the "
        "hero, and the ally, its life gone, is cleared.",
        [
            seat(hand=[RED, BLUE]),
            seat(arena=["shieldbearer-blue"], hand=[YELLOW, "steady-guard-blue"]),
        ],
        [
            play(0, RED),
            passes({"attack": "shieldbearer-blue"}),
            expect(step="attack"),
            passes(times=2),
            expect(
                step="reaction",
                defending=[],
                hand=[0, 2],
                cannot=[can(1, "steady-guard-blue")],
            ),
            passes(),
            expect(
                step="damage",
                life=[40, 40],
                arena=[2, 1],
                zones=[{"card": "shieldbearer-blue", "zone": "graveyard"}],
            ),
        ],
    ),
    scenario(
        "fab-an-ally-s-life-is-reset",
        ["8.2.8b", "4.4.3a", "2.5.3a", "2.5.3b"],
        "An ally dealt 2 damage has 1 life left, and as the end phase resets its life "
        "total it has 3 again.",
        [seat(hand=["follow-through-red", BLUE]), seat(arena=["shieldbearer-blue"])],
        [
            play(0, "follow-through-red"),
            passes({"attack": "shieldbearer-blue"}),
            passes(times=4),
            expect(
                life=[40, 40],
                zones=[{"card": "shieldbearer-blue", "zone": "arena", "life": 1}],
            ),
            end_turn(),
            expect(zones=[{"card": "shieldbearer-blue", "zone": "arena", "life": 3}]),
        ],
    ),
    scenario(
        "fab-an-ally-attacks",
        ["8.2.8c", "8.3.1", "7.2.2b", "7.2.3a"],
        "An ally attacks with its attack ability, hits for its power, and stays in the "
        "arena when the chain closes.",
        [seat(arena=["shieldbearer-blue"]), seat()],
        [
            activate(0, "shieldbearer-blue"),
            passes(),
            expect(chain=["shieldbearer-blue"], step="attack"),
            passes(times=TO_RESOLUTION),
            expect(
                step="action",
                life=[40, 38],
                zones=[{"card": "shieldbearer-blue", "zone": "arena"}],
            ),
        ],
    ),
    scenario(
        "fab-a-flip-card",
        ["9.1.1", "9.1.2", "9.1.3", "9.1.3b", "8.2.13a"],
        "An invocation is played as its front-face, an action, and enters the arena "
        "with its back-face active: an ally with 4 life whose attack hits for 3.",
        [seat(hand=["invoke-ember-drake-blue", BLUE]), seat()],
        [
            expect(can=[can(0, "invoke-ember-drake-blue")]),
            play(0, "invoke-ember-drake-blue"),
            passes(),
            expect(
                actions=[1, 0],
                zones=[{"card": "invoke-ember-drake-blue", "zone": "arena", "life": 4}],
            ),
            activate(0, "invoke-ember-drake-blue"),
            passes(times=TO_RESOLUTION + 1),
            expect(life=[40, 37]),
        ],
    ),
    scenario(
        "fab-marked",
        ["9.3.1", "9.3.2", "9.3.2b", "9.3.3", "8.5.50", "7.5.5"],
        "A marked hero stays marked when it is dealt damage that is not a hit, and is "
        "no longer marked once an opponent's attack hits it.",
        [
            seat(hand=["hunter-s-mark-blue", "flick-blue", RED, BLUE]),
            seat(hero="brisk-recruit"),
        ],
        [
            play(0, "hunter-s-mark-blue", {"target": "brisk-recruit"}),
            passes(),
            expect(
                zones=[
                    {
                        "card": "brisk-recruit",
                        "zone": "arena",
                        "counters": {"marked": 1},
                    }
                ]
            ),
            play(0, "flick-blue", {"target": "player 1"}, PITCH_BLUE),
            passes(),
            expect(
                life=[40, 19],
                zones=[
                    {
                        "card": "brisk-recruit",
                        "zone": "arena",
                        "counters": {"marked": 1},
                    }
                ],
            ),
            play(0, RED),
            passes(times=4),
            expect(
                life=[40, 15],
                zones=[{"card": "brisk-recruit", "zone": "arena", "counters": {}}],
            ),
        ],
    ),
    scenario(
        "fab-a-split-card",
        ["9.2.1", "9.2.2", "9.2.2a", "9.2.3", "5.1.2c"],
        "A split-card is played as one of its sides, which alone it is on the stack: "
        "as Arc Jolt, an instant, in another player's turn, but not as Heave, an "
        "action. A deck holds it only if both sides' supertypes are among the hero's.",
        [seat(hand=[RED, BLUE]), seat(hand=["heave-red"])],
        [
            play(0, RED),
            passes(),
            expect(
                step="attack",
                can=[can(1, "heave-red", back=True)],
                cannot=[can(1, "heave-red")],
            ),
            play(1, "heave-red", {"target": "player 0"}, back=True),
            passes(),
            expect(life=[39, 40], graveyard=[0, 1]),
            deck(
                "blitz",
                "brisk-recruit",
                pool(2, ("heave-red", 1), (RED, 1)),
                "fab.not_hero_card",
            ),
        ],
    ),
    scenario(
        "fab-a-living-legend-is-retired",
        ["9.4"],
        "A hero with the points that make it a Living Legend on its leaderboard is "
        "retired from that leaderboard's format, with its signature weapons: an adult "
        "hero with 1,000 points from Classic Constructed, though not with 999, and a "
        "young hero with 500 from Blitz. Commoner retires no one, and the Living "
        "Legend format takes the retired adult hero.",
        [seat(), seat()],
        [
            deck(
                "cc",
                "aria-edge-of-dawn",
                pool(3),
                "fab.hero_living_legend",
                legends=[ARIA_RETIRED],
            ),
            deck("cc", "aria-edge-of-dawn", pool(3), legends=[legend(ARIA, 999)]),
            deck(
                "cc",
                "aria-edge-of-dawn",
                pool(3),
                "fab.signature_weapon",
                legends=[legend("Someone Else", 1000, weapons=["Training Blade"])],
            ),
            deck(
                "blitz",
                "brisk-recruit",
                pool(2),
                "fab.hero_living_legend",
                legends=[RECRUIT_RETIRED],
            ),
            deck("commoner", "brisk-recruit", pool(2), legends=[RECRUIT_RETIRED]),
            deck("ll", "aria-edge-of-dawn", pool(3), legends=[ARIA_RETIRED]),
        ],
    ),
    scenario(
        "fab-colour",
        ["2.1.1", "2.1.2", "2.1.2a"],
        "An attack reaction that targets a red attack reads the colour strip: the "
        "weapon, printed with no pitch and no colour strip, is no red attack, so the "
        "reaction cannot be played on it, and the red Ember Strike is one, so it gets "
        "+2 power and hits for 6.",
        [
            seat(
                arena=["training-blade"],
                hand=["crimson-edge-red", RED, BLUE],
                actions=2,
            ),
            seat(),
        ],
        [
            activate(0, "training-blade", PITCH_BLUE),
            passes(times=3),
            expect(step="reaction", cannot=[can(0, "crimson-edge-red")]),
            passes(times=2),
            expect(step="resolution", life=[40, 39]),
            play(0, RED),
            passes(times=3),
            expect(step="reaction", can=[can(0, "crimson-edge-red")]),
            play(0, "crimson-edge-red"),
            passes(times=2),
            expect(step="damage", life=[40, 33]),
        ],
    ),
    scenario(
        "fab-pitch-as-an-effect",
        ["8.5.44", "3.14.1", "1.13.3"],
        "An action that pitches two cards puts the two its player chooses into the "
        "pitch zone, and the player gains the resource points they are worth: 1 for "
        "the red Ember Strike and 3 for the blue, the yellow staying in hand.",
        [seat(hand=["tithe-blue", RED, YELLOW, BLUE]), seat()],
        [
            play(0, "tithe-blue"),
            passes({"pitch": RED}, {"pitch": BLUE}),
            expect(
                pitch=[2, 0],
                resources=[4, 0],
                hand=[1, 0],
                actions=[1, 0],
                zones=[
                    {"card": RED, "zone": "pitch"},
                    {"card": BLUE, "zone": "pitch"},
                    {"card": YELLOW, "zone": "hand"},
                ],
            ),
        ],
    ),
    scenario(
        "fab-pitch-needs-every-card",
        ["8.5.44a"],
        "An effect that pitches two cards from a hand of one fails as a whole: the red "
        "Ember Strike is not pitched, and no resource point is gained.",
        [seat(hand=["tithe-blue", RED]), seat()],
        [
            play(0, "tithe-blue"),
            passes(),
            expect(
                pitch=[0, 0],
                resources=[0, 0],
                hand=[1, 0],
                zones=[{"card": RED, "zone": "hand"}],
            ),
        ],
    ),
    scenario(
        "fab-a-trait",
        ["2.13.1", "2.13.2", "2.13.3", "2.13.4"],
        "An action that searches the deck for a card with the Agents of Chaos trait "
        "finds only the one card that has it, though the red Ember Strikes above it "
        "are attacks as well; the trait adds no rules, and the card it found attacks "
        "as any other does.",
        [
            seat(
                hand=["call-the-agents-blue"],
                deck=[RED, RED, "chaos-courier-red"],
            ),
            seat(),
        ],
        [
            play(0, "call-the-agents-blue"),
            passes(),
            expect(
                hand=[1, 0],
                deck=[2, 0],
                zones=[{"card": "chaos-courier-red", "zone": "hand"}],
            ),
            play(0, "chaos-courier-red"),
            passes(times=TO_RESOLUTION),
            expect(life=[40, 37]),
        ],
    ),
    scenario(
        "fab-a-hero-metatype",
        ["2.6.1", "2.6.2", "2.6.3", "2.6.6"],
        "A card whose hero-metatype is Aria may be in a deck for Aria, Edge of Dawn, "
        "and not in one for another hero, though that hero's classes are the card's.",
        [seat(), seat()],
        [
            deck(
                "cc",
                "aria-edge-of-dawn",
                pool(3, ("dawnblade-rite-yellow", 1), (RED, 2)),
            ),
            deck(
                "blitz",
                "brisk-recruit",
                pool(2, ("dawnblade-rite-yellow", 1), (RED, 1)),
                "fab.not_metatype",
            ),
        ],
    ),
    scenario(
        "fab-a-macro",
        ["1.5.1", "1.5.1a", "1.5.1b", "1.5.2", "1.5.3"],
        "A macro in the arena is no card and has no owner. Its controller, as the "
        "rules of play give it, is the one its prevention works for: the red Ember "
        "Strike hits that player's hero for 3. Its controller cannot return it to "
        "their hand as a permanent they own, and destroyed, it goes to no graveyard "
        "but leaves the game. No deck may hold one.",
        [
            seat(hand=[RED, BLUE, "raze-blue"]),
            seat(macros=["sanctum-of-dawn"], hand=["recall-blue"]),
        ],
        [
            expect(arena=[1, 2], cannot=[can(1, "recall-blue")]),
            play(0, RED),
            passes(times=4),
            expect(step="damage", life=[40, 37]),
            passes(times=2),
            expect(step="action"),
            play(0, "raze-blue"),
            passes(),
            expect(arena=[1, 1], graveyard=[2, 0]),
            deck(
                "cc",
                "aria-edge-of-dawn",
                pool(3, ("sanctum-of-dawn", 1), (RED, 2)),
                "fab.macro_in_deck",
            ),
        ],
    ),
    scenario(
        "fab-an-effect-that-stops-a-property-being-added",
        ["6.3.1", "6.3.7"],
        "An aura that says the attacks its player controls can't gain go again applies "
        "before the effects that would give it: Quick Jab keeps the go again it is "
        "printed with, but Follow Through, after Quick Jab, gets the combo's +3 power "
        "and not its go again.",
        [
            seat(
                arena=["frostbite-blue"], hand=["quick-jab-red", "follow-through-red"]
            ),
            seat(),
        ],
        [
            play(0, "quick-jab-red"),
            passes(times=TO_RESOLUTION),
            expect(step="resolution", life=[40, 37], actions=[1, 0]),
            play(0, "follow-through-red"),
            passes(times=TO_RESOLUTION),
            expect(step="resolution", life=[40, 32], actions=[0, 0]),
        ],
    ),
    scenario(
        "fab-removing-a-property-keeps-what-effects-added",
        ["6.3.6", "6.2.1"],
        "An instant that has an attack lose go again takes Quick Jab's printed go "
        "again, but played later on Follow Through it takes nothing: the go again the "
        "combo gives was added by another effect, and stays.",
        [
            seat(hand=["quick-jab-red", "follow-through-red"], actions=2),
            seat(hand=["sap-blue", "sap-blue"]),
        ],
        [
            play(0, "quick-jab-red"),
            passes(times=3),
            play(1, "sap-blue"),
            passes(),
            passes(times=2),
            expect(step="resolution", life=[40, 37], actions=[1, 0]),
            play(0, "follow-through-red"),
            passes(times=3),
            play(1, "sap-blue", {"target": "follow-through-red"}),
            passes(),
            passes(times=2),
            expect(step="resolution", life=[40, 32], actions=[1, 0]),
        ],
    ),
    scenario(
        "fab-power-is-set-before-it-is-added-to",
        ["6.3.2", "6.3.3", "6.3.4"],
        "An effect that sets an attack's power to 1 applies before one that adds to "
        "it, whatever their timestamps: the red Ember Strike given +2 power and then "
        "set to 1 has 3 power, not 1.",
        [seat(hand=[RED, BLUE, "sharpen-yellow"]), seat(hand=["leaden-weight-blue"])],
        [
            play(0, RED),
            passes(times=3),
            play(0, "sharpen-yellow"),
            passes(),
            play(1, "leaden-weight-blue"),
            passes(),
            passes(),
            expect(step="damage", life=[40, 37]),
        ],
    ),
    scenario(
        "fab-replacement-effects-apply-by-kind",
        ["6.5.1", "6.5.4", "6.5.5", "6.5.6", "6.4.9", "6.4.4"],
        "A standard-replacement effect applies before a prevention effect, whoever "
        "controls them: the red Ember Strike's 4 damage is doubled by its player's "
        "aura to 8, and then 1 of it is prevented by the defending player's, so the "
        "hit is for 7, not 6.",
        [
            seat(arena=["bulwark-sigil-blue"]),
            seat(arena=["searing-brand-blue"], hand=[RED, BLUE]),
        ],
        [play(1, RED), passes(times=4), expect(step="damage", life=[33, 40])],
        active=1,
    ),
    scenario(
        "fab-the-turn-player-selects-who-replaces-first",
        ["6.5.2", "6.5.2a", "6.5.3"],
        "When two players' standard-replacement effects could replace one event, the "
        "turn-player selects the player who applies theirs first: with the defending "
        "player selected, 1 is taken from the red Ember Strike's 4 damage before the "
        "attacking player's aura doubles it, and the hit is for 6.",
        [
            seat(arena=["searing-brand-blue"], hand=[RED, BLUE]),
            seat(arena=["dampening-ward-blue"]),
        ],
        [
            play(0, RED),
            passes({"first": "player 1"}, times=4),
            expect(step="damage", life=[40, 34]),
        ],
    ),
]
