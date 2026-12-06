"""Work out the tables of the rules the engine covers in each game from the rule numbers scenarios cite."""

import re

SECTIONS = {
    "1. Game concepts": [
        ("101", "Golden rules"),
        ("102", "Players"),
        ("103", "Starting the game"),
        ("104", "Ending the game"),
        ("105", "Colours"),
        ("106", "Mana"),
        ("107", "Numbers and symbols"),
        ("108", "Cards"),
        ("109", "Objects"),
        ("110", "Permanents"),
        ("111", "Tokens"),
        ("112", "Spells"),
        ("113", "Abilities"),
        ("114", "Emblems"),
        ("115", "Targets"),
        ("116", "Special actions"),
        ("117", "Timing and priority"),
        ("118", "Costs"),
        ("119", "Life"),
        ("120", "Damage"),
        ("121", "Drawing a card"),
        ("122", "Counters"),
    ],
    "2. Parts of a card": [
        ("201", "Name"),
        ("202", "Mana cost and colour"),
        ("205", "Type line"),
        ("208", "Power and toughness"),
        ("209", "Loyalty"),
        ("210", "Defense"),
    ],
    "3. Card types": [
        ("301", "Artifacts"),
        ("302", "Creatures"),
        ("303", "Enchantments"),
        ("304", "Instants"),
        ("305", "Lands"),
        ("306", "Planeswalkers"),
        ("307", "Sorceries"),
        ("308", "Kindreds"),
        ("309", "Dungeons"),
        ("310", "Battles"),
    ],
    "4. Zones": [
        ("400", "General"),
        ("401", "Library"),
        ("402", "Hand"),
        ("403", "Battlefield"),
        ("404", "Graveyard"),
        ("405", "Stack"),
        ("406", "Exile"),
        ("408", "Command"),
    ],
    "5. Turn structure": [
        ("500", "General"),
        ("501", "Beginning phase"),
        ("502", "Untap step"),
        ("503", "Upkeep step"),
        ("504", "Draw step"),
        ("505", "Main phase"),
        ("506", "Combat phase"),
        ("507", "Beginning of combat step"),
        ("508", "Declare attackers step"),
        ("509", "Declare blockers step"),
        ("510", "Combat damage step"),
        ("511", "End of combat step"),
        ("512", "Ending phase"),
        ("513", "End step"),
        ("514", "Cleanup step"),
    ],
    "6. Spells, abilities, and effects": [
        ("601", "Casting spells"),
        ("602", "Activating activated abilities"),
        ("603", "Handling triggered abilities"),
        ("604", "Handling static abilities"),
        ("605", "Mana abilities"),
        ("606", "Loyalty abilities"),
        ("607", "Linked abilities"),
        ("608", "Resolving spells and abilities"),
        ("609", "Effects"),
        ("610", "One-shot effects"),
        ("611", "Continuous effects"),
        ("612", "Text-changing effects"),
        ("613", "Interaction of continuous effects"),
        ("614", "Replacement effects"),
        ("615", "Prevention effects"),
        ("616", "Interaction of replacement and prevention effects"),
    ],
    "7. Additional rules": [
        ("700", "General"),
        ("703", "Turn-based actions"),
        ("704", "State-based actions"),
        ("705", "Flipping a coin"),
        ("707", "Copying objects"),
        ("708", "Face-down spells and permanents"),
        ("709", "Split cards"),
        ("710", "Flip cards"),
        ("711", "Leveler cards"),
        ("712", "Double-faced cards"),
        ("713", "Meld cards"),
        ("715", "Saga cards"),
        ("716", "Adventurer cards"),
        ("717", "Class cards"),
        ("725", "Ending turns and phases"),
        ("726", "The monarch"),
        ("727", "The initiative"),
        ("732", "Day and night"),
        ("733", "Taking shortcuts"),
        ("734", "Handling illegal actions"),
    ],
    "8 and 9. Multiplayer rules and Commander": [
        ("800", "General"),
        ("801", "Limited range of influence"),
        ("802", "Attack multiple players"),
        ("806", "Free-for-all"),
        ("903", "Commander"),
    ],
}

ACTIONS = """
2 Activate, 3 Attach, 4 Behold, 5 Cast, 6 Counter, 7 Create, 8 Destroy, 9 Discard, 10 Double,
11 Triple, 12 Exchange, 13 Exile, 14 Fight, 15 Goad, 16 Investigate, 17 Mill, 18 Play,
19 Regenerate, 20 Reveal, 21 Sacrifice, 22 Scry, 23 Search, 24 Shuffle, 25 Surveil,
26 Tap and untap, 27 Transform, 28 Convert, 29 Fateseal, 30 Clash, 34 Proliferate, 35 Detain,
36 Populate, 37 Monstrosity, 38 Vote, 39 Bolster, 40 Manifest, 41 Support, 42 Meld, 43 Exert,
44 Explore, 46 Adapt, 47 Amass, 48 Learn, 49 Venture into the dungeon, 50 Connive, 53 Incubate,
57 Discover, 58 Cloak, 59 Collect evidence, 60 Suspect, 61 Forage, 62 Manifest dread, 63 Endure
"""

ABILITIES = """
2 Deathtouch, 3 Defender, 4 Double strike, 5 Enchant, 6 Equip, 7 First strike, 8 Flash, 9 Flying,
10 Haste, 11 Hexproof, 12 Indestructible, 13 Intimidate, 14 Landwalk, 15 Lifelink, 16 Protection,
17 Reach, 18 Shroud, 19 Trample, 20 Vigilance, 21 Ward, 22 Banding, 23 Rampage,
24 Cumulative upkeep, 25 Flanking, 26 Phasing, 27 Buyback, 28 Shadow, 29 Cycling, 30 Echo,
31 Horsemanship, 32 Fading, 33 Kicker, 34 Flashback, 35 Madness, 36 Fear, 37 Morph, 38 Amplify,
39 Provoke, 40 Storm, 41 Affinity, 42 Entwine, 43 Modular, 44 Sunburst, 45 Bushido, 46 Soulshift,
47 Splice, 48 Offering, 49 Ninjutsu, 50 Epic, 51 Convoke, 52 Dredge, 53 Transmute, 54 Bloodthirst,
55 Haunt, 56 Replicate, 57 Forecast, 58 Graft, 59 Recover, 60 Ripple, 61 Split second, 62 Suspend,
63 Vanishing, 64 Absorb, 65 Aura swap, 66 Delve, 67 Fortify, 68 Frenzy, 69 Gravestorm,
70 Poisonous, 71 Transfigure, 72 Champion, 73 Changeling, 74 Evoke, 75 Hideaway, 76 Prowl,
77 Reinforce, 78 Conspire, 79 Persist, 80 Wither, 83 Exalted, 85 Cascade, 86 Annihilator,
90 Infect, 91 Battle cry, 93 Undying, 100 Evolve, 102 Fuse, 108 Prowess, 109 Dash, 111 Menace,
118 Skulk, 122 Crew, 126 Improvise, 130 Afflict, 135 Afterlife, 139 Companion, 143 Foretell,
145 Daybound and nightbound, 152 Blitz, 164 Toxic,
168 Disguise, 170 Plot
"""

# The rules the engine has that no scenario cites yet. Every other rule no scenario cites is not built.
BUILT = """
105 108 109 112 116 201 205 208 304 307 401 402 403 404 406 501 505 507 512 609 703 734
701.2 701.3 701.5 701.18 701.24
"""


def keyword_list(section, listed):
    """Turn a list of keyword numbers and names into rows."""
    rows = []
    for entry in listed.split(","):
        number, name = entry.split(maxsplit=1)
        rows.append((f"{section}.{number}", name.strip()))
    return rows


def covers(rule, cited):
    """Whether a cited number is the rule or one of its subrules."""
    return cited == rule or re.fullmatch(re.escape(rule) + r"(\.\d+)?[a-z]?", cited) is not None


def status(rule, uses, built):
    """Say how far a rule is covered, and by what."""
    if uses:
        return "built and tested"
    if rule in built.split():
        return "built, untested"
    return "not built"


def write(sections, built, scenarios):
    """Write a coverage section of the README as Markdown."""
    lines = []
    totals = {}
    for heading, rules in sections.items():
        lines += [
            "",
            f"#### {heading}",
            "",
            "| Rule | Name | Status | Scenarios | Numbers cited |",
            "| --- | --- | --- | --- | --- |",
        ]
        for rule, name in rules:
            uses = [one for one in scenarios if any(covers(rule, cited) for cited in one["rules"])]
            numbers = sorted({cited for one in uses for cited in one["rules"] if covers(rule, cited)})
            mark = status(rule, uses, built)
            totals[mark] = totals.get(mark, 0) + 1
            lines.append(f"| {rule} | {name} | {mark} | {len(uses) or ''} | {', '.join(numbers)} |")
    counts = "; ".join(
        f"{totals.get(mark, 0)} {mark}" for mark in ["built and tested", "built, untested", "not built"]
    )
    return "\n".join([f"Of {sum(totals.values())} rules: {counts}.", *lines])


def table(scenarios):
    """Write Magic's coverage section."""
    sections = {
        **SECTIONS,
        "701. Keyword actions": keyword_list("701", ACTIONS),
        "702. Keyword abilities": keyword_list("702", ABILITIES),
    }
    return write(sections, BUILT, scenarios)


def numbered(listed):
    """Turn a list of numbers and names, one to a line, into rows."""
    rows = []
    for line in listed.strip().splitlines():
        number, name = line.split(maxsplit=1)
        rows.append((number, name))
    return rows


FAB_SECTIONS = {
    "1. Game concepts": """
1.0 General
1.1 Players
1.2 Objects
1.3 Cards
1.4 Attacks
1.5 Macros
1.6 Layers
1.7 Abilities
1.8 Effects
1.9 Events
1.10 Game state
1.11 Priority
1.12 Numbers and symbols
1.13 Assets
1.14 Costs
1.15 Counters
""",
    "2. Object properties": """
2.1 Color
2.2 Cost
2.3 Defense
2.4 Intellect
2.5 Life
2.6 Metatype
2.7 Name
2.8 Pitch
2.9 Power
2.10 Subtypes
2.11 Supertypes
2.12 Text box
2.13 Traits
2.14 Type box
2.15 Types
""",
    "3. Zones": """
3.0 General
3.1 Arena
3.2 Arms
3.3 Arsenal
3.4 Banished
3.5 Chest
3.6 Combat chain
3.7 Deck
3.8 Graveyard
3.9 Hand
3.10 Head
3.11 Hero
3.12 Legs
3.13 Permanent
3.14 Pitch
3.15 Stack
3.16 Weapon
""",
    "4. Game structure": """
4.0 General
4.1 Starting a game
4.2 Start phase
4.3 Action phase
4.4 End phase
4.5 Ending a game
""",
    "5. Layers, cards, and abilities": """
5.1 Playing cards
5.2 Activated abilities
5.3 Resolution abilities and resolving layers
5.4 Static abilities
""",
    "6. Effects": """
6.1 Discrete effects
6.2 Continuous effects
6.3 Continuous effect interactions
6.4 Replacement effects
6.5 Replacement effect interactions
6.6 Triggered effects
""",
    "7. Combat": """
7.0 General
7.1 Layer step
7.2 Attack step
7.3 Defend step
7.4 Reaction step
7.5 Damage step
7.6 Resolution step
7.7 Close step
""",
    "8. Keywords": """
8.1.1 Action
8.1.2 Attack reaction
8.1.3 Defense reaction
8.1.4 Equipment
8.1.5 Hero
8.1.6 Instant
8.1.7 Resource
8.1.8 Token
8.1.9 Weapon
8.2.3 Attack
8.2.4 Aura
8.2.5 Item
8.2.8 Ally
8.3.1 Attack
8.3.2 Battleworn
8.3.3 Blade break
8.3.4 Dominate
8.3.5 Go again
8.3.6 Legendary
8.3.7 Specialization
8.3.8 Arcane barrier
8.3.10 Temper
8.3.22 Overpower
8.3.23 Piercing
8.4.1 Combo
8.5.1 Banish
8.5.2 Create
8.5.3 Deal
8.5.4 Destroy
8.5.5 Discard
8.5.6 Draw
8.5.7 Gain
8.5.8 Gets
8.5.10 Intimidate
8.5.15 Put and return
8.5.19 Search
8.5.20 Shuffle
8.5.44 Pitch
""",
    "9. Additional rules": """
9.1 Double-faced cards
9.2 Split-cards
9.3 Marked
9.4 Living Legend
""",
}

# The rules the engine has for Flesh and Blood that no scenario cites yet.
FAB_BUILT = """
1.0 1.1 1.2 1.3 1.6 1.7 1.8 1.9 1.12 2.2 2.7 2.10 2.11 2.14 2.15 3.0 3.4 3.7 3.8 3.9 3.13 3.15 5.4 6.1
6.4 6.6 8.1.5 8.1.7 8.2.5 8.3.6 8.3.7 8.5.1 8.5.3 8.5.4 8.5.5 8.5.6 8.5.7 8.5.8 8.5.15 8.5.19 8.5.20
"""


def fab_table(scenarios):
    """Write Flesh and Blood's coverage section."""
    sections = {heading: numbered(listed) for heading, listed in FAB_SECTIONS.items()}
    return write(sections, FAB_BUILT, scenarios)
