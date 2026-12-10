"""Flesh and Blood's record for the coverage table.

It holds the sections of its comprehensive rules, and the rules the engine has that no
scenario cites.

The sections are those published at rules.fabtcg.com, read on 2 December 2026.
"""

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
1.0 1.2 1.3 1.6 1.7 1.8 1.9 1.12 2.2 2.7 2.10 2.11 2.14 2.15 3.4 3.7 3.8 3.9 3.13 5.4
6.1 6.4 6.6 8.1.5 8.1.7 8.2.5 8.3.6 8.3.7 8.5.1 8.5.4 8.5.5 8.5.6 8.5.7 8.5.8 8.5.15
8.5.19 8.5.20 9.4
"""
