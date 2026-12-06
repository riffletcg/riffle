"""What the tables of cards and scenarios are written with."""

CREATURE = {"objects": {"types": ["creature"]}}
ANY_TARGET = {"players": True, "objects": {"types": ["creature", "planeswalker", "battle"]}}


def kw(word):
    return {"kind": "keyword", "keyword": word}


def tap_for(mana, **cost):
    return {"kind": "activated", "cost": {"tap": True, **cost}, "effects": [{"add_mana": {"mana": mana}}]}


def spell(targets, effects):
    ability = {"kind": "spell", "effects": effects}
    if targets:
        ability = {"kind": "spell", "targets": targets, "effects": effects}
    return ability


def static(effect, **more):
    return {"kind": "static", **more, "effect": effect}


def basic(name):
    return dict(
        name=name, type=f"Basic Land — {name}", supertypes=["basic"], types=["land"], subtypes=[name.lower()]
    )


def seat(battlefield=(), hand=(), graveyard=(), library=(), **more):
    found = {
        "battlefield": list(battlefield),
        "hand": list(hand),
        "graveyard": list(graveyard),
        "library": list(library),
    }
    return {**{key: value for key, value in found.items() if value}, **more}


def cast(player, card, *choose, alternative=None):
    step = {"player": player, "card": card}
    if alternative:
        step["alternative"] = alternative
    if choose:
        step["choose"] = list(choose)
    return {"cast": step}


def activate(player, card, *choose):
    step = {"player": player, "card": card}
    if choose:
        step["choose"] = list(choose)
    return {"activate": step}


def play(player, card):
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
    step = {}
    if times != 1:
        step["times"] = times
    if choose:
        step["choose"] = list(choose)
    return {"resolve": step}


def expect(**what):
    return {"expect": what}


def held(card, zone, **more):
    """Say that a card is in a zone, with what else is given: its counters, owner, or room."""
    return {"card": card, "zone": zone, **more}


def target(name):
    return {"target": name}


def chosen(name):
    return {"object": name}


def may(player, **what):
    return {"player": player, **what}


def scenario(name, rules, about, players, steps, active=0, **more):
    """Write a scenario; `more` adds to its set-up, as a range of influence."""
    setup = {"players": players, **more}
    if active:
        setup = {"active": active, **setup}
    return {"name": name, "rules": rules, "about": about, "setup": setup, "steps": steps}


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


def assign(creature, to, amount):
    """Answer that a creature assigns this much combat damage to one of several creatures."""
    return {"assign": {"from": creature, "to": to, "amount": amount}}


def end_combat():
    """Have every creature leave combat."""
    return {"end_combat": {}}


def end_turn(*choose):
    """Take the cleanup step, and every cleanup step that follows it."""
    return {"end_turn": {"choose": list(choose)} if choose else {}}


def turn(player, *choose, until=None):
    """Have a player take a turn with every player passing: all of it, or up to a step."""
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
