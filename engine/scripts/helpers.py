"""What the tables of cards and scenarios are written with."""

from functools import partial

PLAYER = {"players": True}
CREATURE = {"objects": {"types": ["creature"]}}
YOUR_CREATURE = {"objects": {"types": ["creature"], "controller": "you"}}
YOUR_CREATURES = {"each": {"types": ["creature"], "controller": "you"}}
ANY_TARGET = {
    "players": True,
    "objects": {"types": ["creature", "planeswalker", "battle"]},
}


def kw(keyword, **more):
    """Write a keyword, with the cost, number, or quality that follows it."""
    return {"kind": "keyword", "keyword": keyword, **more}


def tap_for(mana, **cost):
    """Write a mana ability: tap the permanent, and pay what else is given, for mana."""
    return {
        "kind": "activated",
        "cost": {"tap": True, **cost},
        "effects": [{"add_mana": {"mana": mana}}],
    }


def spell(targets, effects):
    """Write an instant's or sorcery's ability: its targets, if any, and its effects."""
    return {
        "kind": "spell",
        **({"targets": targets} if targets else {}),
        "effects": effects,
    }


def card(kind, name, cost, abilities, **more):
    """Make a card of one card type with no subtypes.

    Such cards include instants, artifacts, and enchantments.
    """
    return {
        **dict(
            name=name,
            type=kind.title(),
            cost=cost,
            types=[kind],
            abilities=list(abilities),
        ),
        **more,
    }


def instant(name, cost, targets, effects, *abilities, kind="instant", **more):
    """Make an instant that does the effects, or with `kind` a sorcery."""
    return card(kind, name, cost, [spell(targets, effects), *abilities], **more)


sorcery = partial(instant, kind="sorcery")


def creature(name, cost, power, toughness, *abilities, subtypes=("tester",), **more):
    """Make a creature card; `more` adds to or replaces what it is given."""
    kinds = " ".join(subtype.title() for subtype in subtypes)
    found = dict(
        name=name,
        type=f"Creature — {kinds}",
        cost=cost,
        types=["creature"],
        subtypes=list(subtypes),
        power=power,
        toughness=toughness,
    )
    if abilities:
        found["abilities"] = list(abilities)
    return {**found, **more}


def triggered(when, *effects, **more):
    """Write a triggered ability; `more` has its targets, condition, or other parts."""
    return {"kind": "triggered", "when": when, "effects": list(effects), **more}


def chapter(number, *effects):
    """Write a Saga's chapter ability: it triggers as lore counters reach its number."""
    return triggered(
        {"counters_put": {"what": "this", "counter": "lore", "reaching": number}},
        *effects,
    )


def pump(what, power, toughness):
    """Give objects power and toughness until the end of the turn."""
    return {
        "continuous": {
            "affects": what,
            "modify": [{"add_power_toughness": [power, toughness]}],
        }
    }


def gain(amount):
    """Have the controller gain life."""
    return {"gain_life": {"amount": amount}}


def static(effect, **more):
    """Write a static ability; `more` gives its condition or the zone it works from."""
    return {"kind": "static", **more, "effect": effect}


def basic(name):
    """Make a basic land card."""
    return dict(
        name=name,
        type=f"Basic Land — {name}",
        supertypes=["basic"],
        types=["land"],
        subtypes=[name.lower()],
    )


def seat(battlefield=(), hand=(), graveyard=(), library=(), **more):
    """Set up a player: the cards in each zone, and what else is given, such as life."""
    found = {
        "battlefield": list(battlefield),
        "hand": list(hand),
        "graveyard": list(graveyard),
        "library": list(library),
    }
    return {**{key: value for key, value in found.items() if value}, **more}


def cast(player, card, *choose, alternative=None, illegal=False):
    """Cast a card, giving the answers its casting asks for.

    With `illegal`, the cast proves illegal.
    """
    step = {"player": player, "card": card}
    if alternative:
        step["alternative"] = alternative
    if choose:
        step["choose"] = list(choose)
    if illegal:
        step["illegal"] = True
    return {"cast": step}


def activate(player, card, *choose):
    """Activate a card's ability, giving the answers its activation asks for."""
    step = {"player": player, "card": card}
    if choose:
        step["choose"] = list(choose)
    return {"activate": step}


def nth(step, number):
    """Make a step activating an ability take the one at this place among those open."""
    return {"activate": {**step["activate"], "ability": number}}


def play(player, card):
    """Play a land."""
    return {"play": {"player": player, "card": card}}


def turn_face_up(player, card, *choose, mana_cost=False):
    """Turn a face-down permanent, named by the card it is, face up."""
    step = {"player": player, "card": card}
    if mana_cost:
        step["mana_cost"] = True
    if choose:
        step["choose"] = list(choose)
    return {"turn_face_up": step}


def resolve(*choose, times=1):
    """Resolve the stack's top, or this many times, giving the answers it asks for."""
    step = {}
    if times != 1:
        step["times"] = times
    if choose:
        step["choose"] = list(choose)
    return {"resolve": step}


def expect(**what):
    """Expect the game to be in this state."""
    return {"expect": what}


def held(card, zone, **more):
    """Say a card is in a zone, with what else is given: counters, owner, or room."""
    return {"card": card, "zone": zone, **more}


def target(name):
    """Answer a choice of target with an object or a player, by name."""
    return {"target": name}


def chosen(name):
    """Answer a choice of an object, by name."""
    return {"object": name}


def may(player, **what):
    """Name a play a player can or cannot make: its kind and the card it uses."""
    return {"player": player, **what}


def scenario(name, rules, about, players, steps, active=0, **more):
    """Write a scenario; `more` adds to its set-up, as a range of influence."""
    setup = {"players": players, **more}
    if active:
        setup = {"active": active, **setup}
    return {
        "name": name,
        "rules": rules,
        "about": about,
        "setup": setup,
        "steps": steps,
    }


def begin(step, *choose):
    """Begin a step, with the answers its turn-based actions ask for."""
    found = {"step": step}
    if choose:
        found["choose"] = list(choose)
    return {"begin": found}


def attack(creature, attacks="player 1"):
    """Answer that a creature attacks a player or a permanent."""
    return {"attack": {"creature": creature, "attacks": attacks}}


def block(creature, blocks):
    """Answer that a creature blocks an attacker."""
    return {"block": {"creature": creature, "blocks": blocks}}


def pair(creature, blocks):
    """Name a creature and an attacker it may or may not block."""
    return {"creature": creature, "blocks": blocks}


def assign(creature, to, amount):
    """Answer that a creature assigns `amount` combat damage to `to`, one of several."""
    return {"assign": {"from": creature, "to": to, "amount": amount}}


def end_combat():
    """Have every creature leave combat."""
    return {"end_combat": {}}


def end_turn(*choose):
    """Take the cleanup step, and every cleanup step that follows it."""
    return {"end_turn": {"choose": list(choose)} if choose else {}}


def turn(player, *choose, until=None):
    """Have a player take a turn, every player passing: all of it, or up to a step."""
    step = {"player": player}
    if until:
        step["until"] = until
    if choose:
        step["choose"] = list(choose)
    return {"turn": step}


def turns(count, *choose):
    """Play the game's first turns with every player passing."""
    step = {"count": count}
    if choose:
        step["choose"] = list(choose)
    return {"turns": step}
