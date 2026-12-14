"""Work out the tables of the rules the engine covers in each game.

The tables come from the rule numbers the scenarios cite.
"""

import re

from fab_coverage import FAB_BUILT, FAB_SECTIONS

# The headline: every numbered rule of the comprehensive rules (effective 6 November
# 2026) a game of free-for-all or Commander can reach, with every multiplayer rule, and
# every keyword action and keyword ability, but for 600 and 900, which only say what
# their sections hold, and 701 and 702, whose keywords are counted one by one.
SECTIONS = {
    "1. Game concepts": """
100 General
101 Golden rules
102 Players
103 Starting the game
104 Ending the game
105 Colours
106 Mana
107 Numbers and symbols
108 Cards
109 Objects
110 Permanents
111 Tokens
112 Spells
113 Abilities
114 Emblems
115 Targets
116 Special actions
117 Timing and priority
118 Costs
119 Life
120 Damage
121 Drawing a card
122 Counters
123 Stickers
""",
    "2. Parts of a card": """
200 General
201 Name
202 Mana cost and colour
203 Illustration
204 Colour indicator
205 Type line
206 Expansion symbol
207 Text box
208 Power and toughness
209 Loyalty
210 Defense
213 Information below the text box
""",
    "3. Card types": """
300 General
301 Artifacts
302 Creatures
303 Enchantments
304 Instants
305 Lands
306 Planeswalkers
307 Sorceries
308 Kindreds
309 Dungeons
310 Battles
""",
    "4. Zones": """
400 General
401 Library
402 Hand
403 Battlefield
404 Graveyard
405 Stack
406 Exile
407 Ante
408 Command
""",
    "5. Turn structure": """
500 General
501 Beginning phase
502 Untap step
503 Upkeep step
504 Draw step
505 Main phase
506 Combat phase
507 Beginning of combat step
508 Declare attackers step
509 Declare blockers step
510 Combat damage step
511 End of combat step
512 Ending phase
513 End step
514 Cleanup step
""",
    "6. Spells, abilities, and effects": """
601 Casting spells
602 Activating activated abilities
603 Handling triggered abilities
604 Handling static abilities
605 Mana abilities
606 Loyalty abilities
607 Linked abilities
608 Resolving spells and abilities
609 Effects
610 One-shot effects
611 Continuous effects
612 Text-changing effects
613 Interaction of continuous effects
614 Replacement effects
615 Prevention effects
616 Interaction of replacement and prevention effects
""",
    "7. Additional rules": """
700 General
703 Turn-based actions
704 State-based actions
705 Flipping a coin
706 Rolling a die
707 Copying objects
708 Face-down spells and permanents
709 Split cards
710 Flip cards
711 Leveler cards
712 Double-faced cards
713 Meld cards
714 Substitute cards
715 Saga cards
716 Adventurer cards
717 Class cards
718 Attraction cards
719 Prototype cards
720 Case cards
721 Omen cards
722 Station cards
723 Preparation cards
724 Controlling another player
725 Ending turns and phases
726 The monarch
727 The initiative
728 Restarting the game
729 Rad counters
730 Subgames
731 Merging with permanents
732 Day and night
734 Handling illegal actions
""",
    "8. Multiplayer rules": """
800 General
801 Limited range of influence
802 Attack multiple players
803 Attack left and attack right options
804 Deploy creatures option
805 Shared team turns option
806 Free-for-all
807 Grand melee variant
808 Team vs. team variant
809 Emperor variant
810 Two-Headed Giant variant
811 Alternating teams variant
""",
    "9. Commander": """
903 Commander
""",
    "701. Keyword actions": """
701.2 Activate
701.3 Attach
701.4 Behold
701.5 Cast
701.6 Counter
701.7 Create
701.8 Destroy
701.9 Discard
701.10 Double
701.11 Triple
701.12 Exchange
701.13 Exile
701.14 Fight
701.15 Goad
701.16 Investigate
701.17 Mill
701.18 Play
701.19 Regenerate
701.20 Reveal
701.21 Sacrifice
701.22 Scry
701.23 Search
701.24 Shuffle
701.25 Surveil
701.26 Tap and untap
701.27 Transform
701.28 Convert
701.29 Fateseal
701.30 Clash
701.34 Proliferate
701.35 Detain
701.36 Populate
701.37 Monstrosity
701.38 Vote
701.39 Bolster
701.40 Manifest
701.41 Support
701.42 Meld
701.43 Exert
701.44 Explore
701.45 Assemble
701.46 Adapt
701.47 Amass
701.48 Learn
701.49 Venture into the dungeon
701.50 Connive
701.51 Open an Attraction
701.52 Roll to visit your Attractions
701.53 Incubate
701.54 The Ring tempts you
701.55 Face a villainous choice
701.56 Time travel
701.57 Discover
701.58 Cloak
701.59 Collect evidence
701.60 Suspect
701.61 Forage
701.62 Manifest dread
701.63 Endure
701.64 Harness
701.65 Airbend
701.66 Earthbend
701.67 Waterbend
701.68 Blight
701.69 Heal
701.70 Recruit
701.71 Empower Jace
701.72 Assimilate
""",
    "702. Keyword abilities": """
702.2 Deathtouch
702.3 Defender
702.4 Double strike
702.5 Enchant
702.6 Equip
702.7 First strike
702.8 Flash
702.9 Flying
702.10 Haste
702.11 Hexproof
702.12 Indestructible
702.13 Intimidate
702.14 Landwalk
702.15 Lifelink
702.16 Protection
702.17 Reach
702.18 Shroud
702.19 Trample
702.20 Vigilance
702.21 Ward
702.22 Banding
702.23 Rampage
702.24 Cumulative upkeep
702.25 Flanking
702.26 Phasing
702.27 Buyback
702.28 Shadow
702.29 Cycling
702.30 Echo
702.31 Horsemanship
702.32 Fading
702.33 Kicker
702.34 Flashback
702.35 Madness
702.36 Fear
702.37 Morph
702.38 Amplify
702.39 Provoke
702.40 Storm
702.41 Affinity
702.42 Entwine
702.43 Modular
702.44 Sunburst
702.45 Bushido
702.46 Soulshift
702.47 Splice
702.48 Offering
702.49 Ninjutsu
702.50 Epic
702.51 Convoke
702.52 Dredge
702.53 Transmute
702.54 Bloodthirst
702.55 Haunt
702.56 Replicate
702.57 Forecast
702.58 Graft
702.59 Recover
702.60 Ripple
702.61 Split second
702.62 Suspend
702.63 Vanishing
702.64 Absorb
702.65 Aura swap
702.66 Delve
702.67 Fortify
702.68 Frenzy
702.69 Gravestorm
702.70 Poisonous
702.71 Transfigure
702.72 Champion
702.73 Changeling
702.74 Evoke
702.75 Hideaway
702.76 Prowl
702.77 Reinforce
702.78 Conspire
702.79 Persist
702.80 Wither
702.81 Retrace
702.82 Devour
702.83 Exalted
702.84 Unearth
702.85 Cascade
702.86 Annihilator
702.87 Level up
702.88 Rebound
702.89 Umbra armor
702.90 Infect
702.91 Battle cry
702.92 Living weapon
702.93 Undying
702.94 Miracle
702.95 Soulbond
702.96 Overload
702.97 Scavenge
702.98 Unleash
702.99 Cipher
702.100 Evolve
702.101 Extort
702.102 Fuse
702.103 Bestow
702.104 Tribute
702.105 Dethrone
702.107 Outlast
702.108 Prowess
702.109 Dash
702.110 Exploit
702.111 Menace
702.112 Renown
702.113 Awaken
702.114 Devoid
702.115 Ingest
702.116 Myriad
702.117 Surge
702.118 Skulk
702.119 Emerge
702.120 Escalate
702.121 Melee
702.122 Crew
702.123 Fabricate
702.124 Partner
702.125 Undaunted
702.126 Improvise
702.127 Aftermath
702.128 Embalm
702.129 Eternalize
702.130 Afflict
702.131 Ascend
702.132 Assist
702.133 Jump-start
702.134 Mentor
702.135 Afterlife
702.136 Riot
702.137 Spectacle
702.138 Escape
702.139 Companion
702.140 Mutate
702.141 Encore
702.142 Boast
702.143 Foretell
702.144 Demonstrate
702.145 Daybound and nightbound
702.146 Disturb
702.147 Decayed
702.148 Cleave
702.149 Training
702.150 Compleated
702.151 Reconfigure
702.152 Blitz
702.153 Casualty
702.154 Enlist
702.155 Read ahead
702.156 Ravenous
702.157 Squad
702.158 Space sculptor
702.159 Visit
702.160 Prototype
702.161 Living metal
702.162 More Than Meets the Eye
702.163 For Mirrodin!
702.164 Toxic
702.165 Backup
702.166 Bargain
702.167 Craft
702.168 Disguise
702.169 Solved
702.170 Plot
702.171 Saddle
702.172 Spree
702.173 Freerunning
702.174 Gift
702.175 Offspring
702.176 Impending
702.177 Exhaust
702.178 Max speed
702.179 Start your engines!
702.180 Harmonize
702.181 Mobilize
702.182 Job select
702.183 Tiered
702.184 Station
702.185 Warp
702.186 ∞ (Infinity)
702.187 Mayhem
702.188 Web-slinging
702.189 Firebending
702.190 Sneak
702.191 Increment
702.192 Paradigm
702.193 Power-up
702.194 Teamwork
702.195 Storied
702.196 Beam me up
""",
}

# The rules outside the headline: the casual variants other than Commander, with the
# card types and keywords only they use, and the players' shortcuts.
SHORTCUTS = (
    "Out of scope: the players' shortcuts, since the engine plays every action "
    "explicitly and never needs them"
)
APART = {
    "Casual variants other than Commander": """
211 Hand modifier
212 Life modifier
311 Planes
312 Phenomena
313 Vanguards
314 Schemes
315 Conspiracies
701.31 Planeswalk
701.32 Set in motion
701.33 Abandon
702.106 Hidden agenda
901 Planechase
902 Vanguard
904 Archenemy
905 Conspiracy draft
""",
    SHORTCUTS: """
733 Taking shortcuts
""",
}

# The rules the engine has that no scenario cites yet. Every other rule no scenario
# cites is not built.
BUILT = ""

GENERAL = (
    "A section's opening rule, which only says what the section holds; "
    "its subrules are cited where built."
)
NO_PLAY = "A part of the printed card that plays no part in a game."
MULTIPLAYER = (
    "A multiplayer option or variant not played yet: the engine plays free-for-all, "
    "with attacks on several players and the limited range of influence option."
)
VARIANT = (
    "A casual variant other than free-for-all and Commander, which the engine does "
    "not play."
)
UNFINITY = "Needs an attraction deck or sticker sheets, which the runner does not deal."
NEWEST = (
    "One of the newest keywords: its rules still need reading, then a behaviour and "
    "a scenario."
)


def needs(primitive):
    """Say what an engine primitive a rule waits on."""
    return f"Needs an engine primitive the language lacks: {primitive}."


# Why each rule no scenario cites is not built.
REASONS = {
    "100": GENERAL,
    "200": GENERAL,
    "300": GENERAL,
    "123": UNFINITY,
    "203": NO_PLAY,
    "206": NO_PLAY,
    "213": NO_PLAY,
    "204": (
        "A card's colours are the behaviour's colours field, so a colour indicator has "
        "nothing of its own to build."
    ),
    "207": "The behaviour language stands for the text box; no scenario reads the "
    "printed text itself.",
    "211": VARIANT,
    "212": VARIANT,
    "311": VARIANT,
    "312": VARIANT,
    "313": VARIANT,
    "314": VARIANT,
    "315": VARIANT,
    "407": "Ante is played in no sanctioned format, and the engine plays none of its "
    "cards.",
    "706": needs("an effect that rolls a die and reads the result"),
    "714": (
        "Substitute cards stand in for double-faced cards at a table; the engine deals "
        "the cards themselves."
    ),
    "718": UNFINITY,
    "719": needs("a card cast with a second set of mana cost, power, and toughness"),
    "720": needs("a Case's solved designation, checked at its controller's end step"),
    "721": needs("an Omen spell shuffled into its owner's library as it resolves"),
    "722": needs("a Spacecraft's charge counters and the station threshold"),
    "723": needs("a Preparation card's two halves"),
    "729": needs("rad counters milled at the precombat main phase"),
    "730": "Subgames are played only by a card banned in every format.",
    "731": needs("a merged permanent made of several cards"),
    "803": MULTIPLAYER,
    "804": MULTIPLAYER,
    "805": MULTIPLAYER,
    "807": MULTIPLAYER,
    "808": MULTIPLAYER,
    "809": MULTIPLAYER,
    "810": MULTIPLAYER,
    "811": MULTIPLAYER,
    "901": VARIANT,
    "902": VARIANT,
    "904": VARIANT,
    "905": VARIANT,
    "701.31": VARIANT,
    "701.32": VARIANT,
    "701.33": VARIANT,
    "701.45": "Assembling needs a Contraption deck, which the runner does not deal.",
    "701.51": UNFINITY,
    "701.52": UNFINITY,
    "701.54": needs("the Ring emblem and its ring-bearer designation"),
    "701.55": needs("a choice between two effects made by an opponent"),
    "702.48": needs(
        "an alternative cost lowered by the mana cost of the permanent sacrificed for "
        "it, at instant speed"
    ),
    "702.76": needs(
        "the creature types of the creatures that dealt combat damage this turn, in "
        "the game's history"
    ),
    "702.82": needs(
        "sacrificing any number of creatures as a permanent enters, and counting them"
    ),
    "702.94": needs("revealing the first card drawn in a turn as it is drawn"),
    "702.95": needs("pairing two creatures"),
    "702.96": needs("a spell whose targets become every object it could target"),
    "702.99": needs("a card encoded on a creature and cast again as a copy"),
    "702.103": needs("a creature card cast as an Aura"),
    "702.104": needs("a choice between two effects made by an opponent"),
    "702.106": VARIANT,
    "702.116": needs("token copies put onto the battlefield attacking other players"),
    "702.119": needs(
        "an alternative cost lowered by the mana value of the creature sacrificed for "
        "it"
    ),
    "702.120": needs("modes chosen with an extra cost for each beyond the first"),
    "702.127": needs(
        "a split card whose halves are each cast only from their own zone"
    ),
    "702.132": needs("another player paying part of a spell's cost"),
    "702.140": needs("a merged permanent made of several cards"),
    "702.141": needs("token copies put onto the battlefield attacking each opponent"),
    "702.144": needs("a copy of a spell given to an opponent"),
    "702.148": needs("a spell whose text changes when an alternative cost is paid"),
    "702.150": needs("Phyrexian mana paid with loyalty"),
    "702.151": needs(
        "an Equipment creature that stops being a creature while attached"
    ),
    "702.155": needs("a Saga entering with the chapter its controller chooses"),
    "702.158": UNFINITY,
    "702.159": UNFINITY,
    "702.160": needs(
        "a card cast with a second set of mana cost, power, and toughness"
    ),
    "702.169": needs(
        "a Case's solved designation, checked at its controller's end step"
    ),
    "702.172": needs("modes each with an extra cost"),
    "702.174": needs("a gift given to an opponent of the caster's choice"),
    "702.178": needs("each player's speed, which rises once a turn"),
    "702.179": needs("each player's speed, which rises once a turn"),
    "702.183": needs("modes each with an extra cost"),
    "702.184": needs("a Spacecraft's charge counters and the station threshold"),
    "702.88": needs("a condition that the spell was cast from its owner's hand"),
    "702.89": needs("an effect that removes all damage from a permanent"),
    "702.98": needs(
        "counters a permanent's controller may choose not to have it enter with"
    ),
    "702.101": needs(
        "a cost paid as an ability resolves, with effects done only if it is paid"
    ),
    "702.105": needs(
        "the most life any player has, to compare the defending player's with"
    ),
    "702.110": needs("the event of a creature exploiting another, even itself"),
    "702.113": needs(
        "a target and effects a spell has only when cast for an alternative cost"
    ),
    "702.117": needs(
        "an alternative cost open only once its caster has cast another spell this turn"
    ),
    "702.121": needs("the number of opponents attacked this combat"),
    "702.125": needs("a cost reduction counted for each opponent"),
    "702.128": needs(
        "a token copy of the card exiled to pay the cost, with no mana cost"
    ),
    "702.129": needs(
        "a token copy of the card exiled to pay the cost, with no mana cost"
    ),
    "702.131": needs(
        "the city's blessing, a designation every player may have at once"
    ),
    "702.136": needs(
        "a choice, as a permanent enters, between a +1/+1 counter and haste"
    ),
    "702.137": needs(
        "an alternative cost open only once an opponent has lost life this turn"
    ),
    "702.142": needs("whether a creature attacked this turn"),
    "702.146": needs("an alternative cost that casts the card transformed"),
    "702.154": needs(
        "an optional cost paid as a creature attacks, by tapping one that does not"
    ),
    "702.162": needs("an alternative cost that casts the card transformed"),
    "702.165": needs(
        "the abilities printed after a keyword, given to another creature"
    ),
    "702.167": needs(
        "a cost exiling materials from permanents and graveyard cards together"
    ),
    "702.171": needs("a designation that lasts until the end of the turn"),
    "702.173": needs("which creatures dealt combat damage this turn"),
    "702.177": needs(
        "an activated ability that may be activated once, counted as it is"
    ),
    "702.180": needs("a cost reduced by the power of a creature tapped to pay it"),
    "702.181": needs("tokens created tapped and attacking"),
}
for _rule in [
    "701.64",
    "701.65",
    "701.66",
    "701.67",
    "701.68",
    "701.69",
    "701.70",
    "701.71",
    "701.72",
    "702.186",
    "702.187",
    "702.188",
    "702.189",
    "702.190",
    "702.191",
    "702.192",
    "702.193",
    "702.194",
    "702.195",
    "702.196",
]:
    REASONS[_rule] = NEWEST


def covers(rule, cited):
    """Say whether a cited number is the rule or one of its subrules."""
    return (
        cited == rule
        or re.fullmatch(re.escape(rule) + r"(\.\d+)?[a-z]?", cited) is not None
    )


def status(rule, uses, built):
    """Say how far a rule is covered, and by what."""
    if uses:
        return "built and tested"
    if rule in built.split():
        return "built, untested"
    return "not built"


def write(sections, built, scenarios, reasons=None, counted="rules"):
    """Write a coverage section of the README, its totals line naming what it counts."""
    lines = []
    totals = {}
    for heading, rules in sections.items():
        lines += [
            "",
            f"#### {heading}",
            "",
            "| Rule | Name | Status | Scenarios | Numbers cited, or why it is not "
            "built |",
            "| --- | --- | --- | --- | --- |",
        ]
        for rule, name in rules:
            uses = [
                one
                for one in scenarios
                if any(covers(rule, cited) for cited in one["rules"])
            ]
            numbers = sorted(
                {cited for one in uses for cited in one["rules"] if covers(rule, cited)}
            )
            mark = status(rule, uses, built)
            totals[mark] = totals.get(mark, 0) + 1
            why = (
                (reasons or {}).get(rule, "")
                if mark == "not built"
                else ", ".join(numbers)
            )
            lines.append(f"| {rule} | {name} | {mark} | {len(uses) or ''} | {why} |")
    counts = "; ".join(
        f"{totals.get(mark, 0)} {mark}"
        for mark in ["built and tested", "built, untested", "not built"]
    )
    return "\n".join([f"Of {sum(totals.values())} {counted}: {counts}.", *lines])


def numbered(listed):
    """Turn a list of numbers and names, one to a line, into rows."""
    rows = []
    for line in listed.strip().splitlines():
        number, name = line.split(maxsplit=1)
        rows.append((number, name))
    return rows


def table(scenarios):
    """Write Magic's coverage section: the headline's rules, then those outside it."""
    sections = {heading: numbered(listed) for heading, listed in SECTIONS.items()}
    apart = {heading: numbered(listed) for heading, listed in APART.items()}
    outside = write(apart, BUILT, scenarios, REASONS, "rules outside the headline")
    return f"{write(sections, BUILT, scenarios, REASONS)}\n\n{outside}"


def fab_table(scenarios):
    """Write Flesh and Blood's coverage section."""
    sections = {heading: numbered(listed) for heading, listed in FAB_SECTIONS.items()}
    return write(sections, FAB_BUILT, scenarios)
