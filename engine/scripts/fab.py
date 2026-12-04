"""Flesh and Blood's cards and scenarios.

The first nine cards are the platform's catalog fixture, with its values and, as there, no rules
text. The rest are made up to show the rules a scenario cites. Cards are named by item id, since
the cards of a pitch triplet share a name. Every rule number is the comprehensive rules'.
"""

COLOURS = {1: "red", 2: "yellow", 3: "blue"}
ATTACKING = {"objects": {"attacking": True, "controller": "you"}}


def qualifier(card):
    """Name the colour a list tells a card from the others of its name by: its pitch's, if it has one."""
    return COLOURS.get(card.get("pitch"))


def item(card):
    """Make a card's item id: its name, and its colour when it has a pitch."""
    words = "".join(letter if letter.isalnum() else "-" for letter in card["name"].lower())
    slug = "-".join(word for word in words.split("-") if word)
    return f"{slug}-{qualifier(card)}" if qualifier(card) else slug


def card(name, kinds, classes=("generic",), subtypes=(), abilities=(), **values):
    """Make a card: its classes and talents are its supertypes, as a type line lists them."""
    kind_words = " ".join(word.title() for word in [*classes, *kinds, *subtypes])
    made = dict(name=name, type=kind_words, supertypes=list(classes), types=list(kinds), **values)
    if subtypes:
        made["subtypes"] = list(subtypes)
    if abilities:
        made["abilities"] = list(abilities)
    return made


def attack(name, cost, power, pitch, *abilities):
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
    ability = {"kind": "spell", "effects": list(effects)}
    if targets:
        ability = {"kind": "spell", "targets": list(targets), "effects": list(effects)}
    return ability


SPARK = card("Spark", ["token"], subtypes=["aura"])

CARDS = [
    attack("Ember Strike", "{1}", 4, 1),
    attack("Ember Strike", "{1}", 3, 2),
    attack("Ember Strike", "{1}", 2, 3),
    card("Aria, Edge of Dawn", ["hero"], classes=("light", "warrior"), life=40, intellect=4),
    card("Gilded Wing", ["action"], classes=("light", "warrior"), cost="{1}", pitch=2),
    SPARK,
    card("Overreach", ["instant"], cost="{1}", pitch=3),
    card("Plated Gauntlet", ["equipment"], subtypes=["arms"], defense=1),
    card("Steel Saber", ["weapon"], classes=("warrior",), subtypes=["sword", "1h"], power=2),
    card("Brisk Recruit", ["hero"], classes=("light", "warrior"), subtypes=["young"], life=20, intellect=4),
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
                {"continuous": {"affects": {"target": 0}, "modify": [{"add_power_toughness": [2, 0]}]}},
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
    card("Training Blade", ["weapon"], subtypes=["sword", "1h"], power=1, abilities=[weapon_attack("{1}")]),
    card("Brittle Helm", ["equipment"], subtypes=["head"], defense=2, abilities=[kw("blade break")]),
    card("Worn Vambrace", ["equipment"], subtypes=["arms"], defense=2, abilities=[kw("battleworn")]),
    card("Tempered Greaves", ["equipment"], subtypes=["legs"], defense=1, abilities=[kw("temper")]),
    card(
        "Flick",
        ["instant"],
        cost="{1}",
        defense=2,
        pitch=3,
        abilities=[does({"damage": {"amount": 1, "to": {"target": 0}}}, targets=[{"players": True}])],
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
            does({"create_tokens": {"token": {k: v for k, v in SPARK.items() if k != "type"}}}),
            kw("go again"),
        ],
    ),
    card("Scholar's Rite", ["action"], classes=("wizard",), cost="{0}", defense=2, pitch=3),
    card("Great Maul", ["weapon"], subtypes=["hammer", "2h"], power=4, abilities=[weapon_attack("{2}")]),
    card("Stout Cuirass", ["equipment"], subtypes=["chest"], defense=1, abilities=[kw("arcane barrier", 1)]),
    card("Quick Greaves", ["equipment"], subtypes=["legs"], defense=1),
    card(
        "Brace",
        ["instant"],
        cost="{0}",
        pitch=3,
        abilities=[
            does(
                {"continuous": {"affects": {"target": 0}, "modify": [{"add_defense": 2}]}},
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
        {"kind": "triggered", "when": {"attacks": {"what": "this"}}, "effects": [{"intimidate": {}}]},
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
            does({"damage": {"amount": 2, "to": {"target": 0}, "arcane": True}}, targets=[{"players": True}])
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
                    "modify": [{"add_power_toughness": [3, 0]}, {"gain": [kw("go again")]}],
                }
            },
        },
    ),
    attack("Sudden Strike", "{0}", 2, 1, kw("as an instant")),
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
]


def seat(hero="aria-edge-of-dawn", **zones):
    """Make a player's side: the hero, and the cards in each zone."""
    return {"hero": hero, **zones}


def play(player, name, *choose):
    step = {"player": player, "card": name}
    if choose:
        step["choose"] = list(choose)
    return {"play": step}


def activate(player, name, *choose):
    step = {"player": player, "card": name}
    if choose:
        step["choose"] = list(choose)
    return {"activate": step}


def passes(*choose, times=1):
    """Every player passes in a row, as often as said."""
    step = {}
    if times != 1:
        step["times"] = times
    if choose:
        step["choose"] = list(choose)
    return {"pass": step}


def end_turn(*choose):
    return {"end_turn": {"choose": list(choose)} if choose else {}}


def expect(**what):
    return {"expect": what}


def can(player, name):
    return {"player": player, "play": name}


def scenario(name, rules, about, players, steps, step=None):
    setup = {"players": players}
    if step:
        setup = {"step": step, "players": players}
    return {"name": name, "rules": rules, "about": about, "setup": setup, "steps": steps}


RED, YELLOW, BLUE = "ember-strike-red", "ember-strike-yellow", "ember-strike-blue"
PITCH_BLUE = {"pitch": BLUE}
# From an attack played until its Resolution Step: the Attack, Defend, Reaction, Damage, and
# Resolution Steps each begin in turn.
TO_RESOLUTION = 5

SCENARIOS = [
    scenario(
        "fab-start-of-game",
        ["4.1.2", "4.1.5", "4.1.8", "4.1.10", "2.4.1", "2.5.1", "3.11.4"],
        "Each hero and its weapons and equipment start in the arena, each player's life is the hero's, and "
        "each player draws up to the hero's intellect: four cards of six, and four of five.",
        [
            seat(arena=["plated-gauntlet", "steel-saber"], deck=[RED, RED, YELLOW, YELLOW, BLUE, BLUE]),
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
        ["4.2.1", "4.2.2", "4.2.3"],
        "What triggers at the start of a turn resolves in the Start Phase, with no player getting priority, "
        "and then the action phase begins: an aura that gains its controller 1 life at the start of their "
        "turn does so on their turn and not on the other player's.",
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
        "The turn-player has one action point. Playing a non-attack action spends it, and with none left a "
        "second action cannot be played, though the resource points left over from the pitch would pay for "
        "it.",
        [seat(hand=["gilded-wing-yellow", "gilded-wing-yellow", BLUE]), seat()],
        [
            expect(actions=[1, 0], can=[can(0, "gilded-wing-yellow")]),
            play(0, "gilded-wing-yellow", PITCH_BLUE),
            passes(),
            expect(actions=[0, 0], resources=[2, 0], cannot=[can(0, "gilded-wing-yellow")]),
        ],
    ),
    scenario(
        "fab-pitching-pays-a-cost",
        ["1.14.2d", "1.14.3", "1.13.3a", "2.8.1", "3.14.1", "5.1.7"],
        "A card that costs 1 is paid for by pitching a card worth 3 from hand: the pitched card goes to the "
        "pitch zone, and the 2 resource points left over stay with the player.",
        [seat(hand=[RED, BLUE]), seat()],
        [
            play(0, RED),
            expect(pitch=[1, 0], resources=[2, 0], hand=[0, 0], zones=[{"card": BLUE, "zone": "pitch"}]),
        ],
    ),
    scenario(
        "fab-a-card-cannot-pay-for-itself",
        ["1.14.2b", "5.1.7a", "5.1.2"],
        "A card is on the stack while its cost is paid, so as the only card in hand it cannot be pitched to "
        "pay for itself, and it cannot be played.",
        [seat(hand=[BLUE]), seat()],
        [expect(cannot=[can(0, BLUE)])],
    ),
    scenario(
        "fab-nothing-is-pitched-that-is-not-needed",
        ["1.14.3b", "1.14.2d"],
        "A player with a resource point left over pays a cost of 1 with it, and pitches nothing.",
        [seat(hand=[RED, BLUE], resources=1), seat()],
        [play(0, RED), expect(pitch=[0, 0], resources=[0, 0], hand=[1, 0])],
    ),
    scenario(
        "fab-the-end-phase",
        ["4.4.3c", "4.4.3d", "4.4.3e", "4.4.3f", "4.4.4", "4.3.4"],
        "When every player passes with the stack empty and the chain closed, the action phase ends. The "
        "pitched card goes to the bottom of its owner's deck, every action and resource point is lost, and "
        "the turn-player draws up to the hero's intellect; on the first turn every player does.",
        [
            seat(hand=["gilded-wing-yellow", BLUE, RED], deck=[YELLOW, YELLOW, YELLOW, YELLOW]),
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
        ],
        "An attack goes to the combat chain once every player passes. The defending hero's player defends "
        "with a card from hand and an equipment; the attack's 4 power against 3 defense hits for 1. When "
        "the chain closes the equipment stays in the arena and the cards go to their owners' graveyards.",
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
                zones=[{"card": "plated-gauntlet", "zone": "arena"}, {"card": YELLOW, "zone": "graveyard"}],
            ),
        ],
    ),
    scenario(
        "fab-go-again-on-an-attack",
        ["8.3.5b", "7.6.2", "7.6.3a", "7.0.1a", "8.1.1b", "7.0.3a"],
        "An attack with go again gives its player an action point as its Resolution Step begins. Then "
        "another attack may be played and the chain goes on, but a non-attack action may not be played "
        "while the chain is open.",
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
        ["8.3.5a", "5.3.5", "1.13.2a"],
        "A non-attack action with go again gives its player an action point after its other effects, so a "
        "second action may be played.",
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
        "A defense reaction is played only in the Reaction Step, by the player whose hero is attacked, and "
        "as it resolves it becomes a defending card: 3 defense against 4 power lets 1 through.",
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
        ["7.4.2a", "8.1.2a", "8.1.2b", "6.2.1", "2.9.3"],
        "An attack reaction is played only in the Reaction Step, by the player who controls the attack: it "
        "gives the attack 2 more power and is cleared as it resolves, and the attack hits for 6.",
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
        ["8.3.4", "8.3.4a", "8.3.4b", "7.4.2c", "7.3.2b"],
        "An attack with dominate is defended by at most one card from hand: an equipment may join it, but no "
        "defense reaction may be played. 6 power against 3 defense hits for 3.",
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
        ["8.1.6a", "1.11.4a", "1.11.3", "8.1.1a"],
        "A player who is not the turn-player may play an instant whenever they have priority, here in the "
        "Attack Step, but not an action.",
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
        ["8.3.1", "8.3.1a", "7.2.2b", "5.2.1a", "8.1.9", "1.4.3"],
        "A weapon's attack ability is an attack of its own: as it resolves the weapon becomes the attack of "
        "a chain link, and stays in the arena when the chain closes. Its ability may be activated once a "
        "turn, even with an action point and resources to spare.",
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
        "At the end of the turn the turn-player puts a card from hand into the empty arsenal, face down.",
        [seat(hand=[RED, YELLOW], deck=[BLUE, BLUE, BLUE, BLUE]), seat()],
        [
            end_turn({"arsenal": RED}),
            expect(arsenal=[1, 0], hand=[4, 0], zones=[{"card": RED, "zone": "arsenal"}]),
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
        ["4.5.3a", "4.5.2a", "1.10.2a", "2.5.3e", "2.5.3f"],
        "A hit for more than the hero's life leaves it at 0, never below, and its player loses as a game "
        "state action, so the other player wins.",
        [seat(hand=[RED, BLUE]), seat(life=3)],
        [play(0, RED), passes(times=4), expect(life=[40, 0], lost=[1])],
    ),
    scenario(
        "fab-both-heroes-at-zero-draw",
        ["4.5.4a"],
        "When the last two heroes' lives reach 0 at once, the game is a draw.",
        [seat(hand=["twin-flare-blue", BLUE], life=1), seat(life=1)],
        [play(0, "twin-flare-blue"), passes(), expect(life=[0, 0], drawn=True, lost=[])],
    ),
    scenario(
        "fab-blade-break",
        ["8.3.3", "7.7.3", "7.7.5"],
        "An equipment with blade break that defended is destroyed when the combat chain closes; one without "
        "blade break goes back to its zone.",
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
        "When the combat chain closes, an equipment with battleworn or temper that defended gets a -1 "
        "defense counter, and one with temper that has no defense left is destroyed.",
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
                    {"card": "worn-vambrace", "zone": "arena", "counters": {"-1 defense": 1}},
                    {"card": "tempered-greaves", "zone": "graveyard"},
                ],
            ),
        ],
    ),
    scenario(
        "fab-a-token-aura",
        ["8.1.8", "8.2.4a", "8.5.2", "3.0.5a"],
        "An action makes a Spark token, an aura, which stays in the arena as a permanent; the action's go "
        "again gives back the action point.",
        [seat(hand=["kindle-yellow"]), seat()],
        [
            play(0, "kindle-yellow"),
            passes(),
            expect(actions=[1, 0], zones=[{"card": "spark", "zone": "arena"}]),
        ],
    ),
    scenario(
        "fab-equipment-zones",
        ["4.1.4a", "3.0.2", "3.2.2", "3.5.2", "3.10.2", "3.12.2", "3.16.2a", "8.5.41c"],
        "A player starts the game with at most one equipment in each of the head, chest, arms, and legs "
        "zones and two weapon zones' worth of weapons, a two-handed weapon filling both: a second head "
        "equipment, and a two-handed weapon once both weapon zones are full, stay out of the arena.",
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
        ["2.3.3", "2.3.1", "6.2.1"],
        "An effect that gives the defending card +2 defense, its only target, raises what it adds to the "
        "chain link: the yellow Ember Strike defends for 4 against 4 power, and no damage is dealt.",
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
        "A +1 power counter on a weapon adds to its power: the Training Blade attacks for 2.",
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
        ["8.5.10", "8.5.10a", "4.4.2"],
        "An attack that intimidates as it attacks has the defending hero's player banish a card from hand at "
        "random, face down, so it cannot defend; it returns to that hand as the end phase begins.",
        [seat(hand=["glower-red", BLUE], deck=[RED, RED, RED, RED]), seat(hand=[YELLOW])],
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
        "An attack with overpower is defended by at most one action card: a second Ember Strike may not join "
        "the first, but an equipment may, and so may a defense reaction, which is not an action card.",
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
        "An attack with piercing 1 that an equipment defends gets +1 power: 4 against the gauntlet's 1 hits "
        "for 3.",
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
        "A hero with arcane barrier 1 who would be dealt 2 arcane damage may pay 1 to prevent 1 of it, "
        "pitching their only card to pay.",
        [seat(hand=["arcane-bolt-blue", BLUE]), seat(arena=["stout-cuirass"], hand=[BLUE])],
        [
            play(0, "arcane-bolt-blue", {"target": "player 1"}),
            passes({"yes": {}}),
            expect(life=[40, 39], pitch=[1, 1]),
        ],
    ),
    scenario(
        "fab-combo",
        ["8.4.1"],
        "An attack whose combo names the last attack this combat chain gets what the combo gives: after "
        "Quick Jab, Follow Through has 5 power and go again.",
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
        ["8.1.1d", "5.1.6b", "7.0.1a", "5.3.1a", "3.15.7", "7.6.3b"],
        "An attack that may be played as an instant is played in the Reaction Step for no action point. It "
        "waits in the queue until the active chain link resolves, and then becomes the next chain link.",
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
        "With three players an attack's player chooses which opponent's hero it attacks. A player whose "
        "hero's life is gone loses, and the game goes on between the other two.",
        [seat(hand=[RED, BLUE]), seat(), seat(life=3)],
        [
            play(0, RED),
            passes({"attack": "player 2"}),
            expect(step="attack"),
            passes(times=4),
            expect(life=[40, 40, 0], lost=[2], drawn=False),
        ],
    ),
]
