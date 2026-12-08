# List text

One parser reads every shape of list that people paste: a deck, a sideboard, a commander and a companion, a cube, and an army. This page says what it reads; `vectors.jsonl` beside it holds an example of every rule, and where the two disagree the vectors are right.

Reading text needs nothing but the text and the game. It gives a `list_text` result: a title if the text has one, the entries in order, and a problem for every line that could not be read. Matching the entries to items is a second step, described at the end.

## Every game

- A byte-order mark at the start is ignored. Lines may end in a line feed or in a carriage return and a line feed. Space at either end of a line is ignored.
- A blank line means nothing by itself, except where a rule below says so.
- A line that starts with `#` or `//` is a comment. A line that holds a web address, which is any line with `://` in it, is ignored.
- Every other line becomes an entry, part of an entry, a change of section, or a problem. No line is dropped without a trace, except the lines an army's text puts before its first header.
- An entry keeps its line number, counted from one, and the line as it was written.
- A count may be written `4`, `4x`, `4X`, or `4×`. A line with no count is one copy. A name that begins with a number therefore needs a count before it.
- A count of zero leaves the line out, with the warning `list.zero_count`. A count too large to hold gives `list.count_too_large`. A line with a count and nothing else, or with a printing and no name, gives `list.unreadable_line`.
- A game the core does not know gives `list.unknown_game` and no entries.

## Sections

An entry belongs to a section. A section is a path of lower-case names joined by `/`, such as `main`, `sideboard`, or `main/lands`.

## Card games

The games read as lists of cards are `mtg`, `fab`, and `hs`.

**Headers.** A line that is a section's name starts that section. The name may end in a colon, in a count in parentheses, or in both, and may be written in any case.

| Header | Section |
| --- | --- |
| `Deck`, `Main`, `Mainboard`, `Maindeck`, `Main deck` | `main` |
| `Sideboard`, `Side` | `sideboard`; `inventory` in `fab` |
| `Maybeboard`, `Maybe`, `Considering` | `maybeboard` |
| `About` | the list's own description; see below |
| `Commander`, `Commanders` (`mtg`) | `commander` |
| `Companion`, `Tokens`, `Attractions`, `Stickers` (`mtg`) | the same name |
| `Hero`, `Weapons`, `Equipment`, `Inventory` (`fab`) | the same name |

A comment that holds a header, such as `// Sideboard`, is that header.

A Flesh and Blood list has no sideboard: the cards a player may bring in between games are its inventory (Tournament Rules and Policy 3.3). So in `fab`, every way of naming the sideboard below, a header, `SB:`, or a blank line, puts the entry in `inventory`.

Any other line that has no count and ends in a colon or in a count in parentheses, such as `Creatures (14)` or `Lands:`, starts a section of the list's own inside the current top section: `main/creatures`, `sideboard/hate`.

**No headers.** In a text with no header, the first blank line after an entry of the main section starts the sideboard.

**Lines about the list.** Under `About`, a line `Name <title>` gives the list's title, and other lines are ignored. Anywhere, a line `Name: <title>` or `Title: <title>` gives the title, and lines with the keys `Format`, `Class`, `Author`, and `Date` are ignored.

**Keyed lines** (`fab`). `Hero: <name>` is one entry in `hero`. `Weapon:`, `Weapons:`, and `Equipment:` hold names separated by commas, one entry each.

**An entry's line** is read in this order:

1. A prefix `SB:` puts the entry in the sideboard, whatever the section.
2. The count, which may also be written in parentheses: `(3) Command and Conquer`.
3. A set in brackets before the name: `1 [CMR] Sol Ring`.
4. Marks after the name and the printing, in any number and any order:
   - `*F*` is a foil and `*E*` an etched foil. `*CMDR*` puts the entry in `commander`. Any other word between asterisks is a tag.
   - `#word` is a tag, and so is `#!word`.
   - A note after a lone `#` is a tag, unless it starts with `!` and names a section, as in `# !Commander`, which puts the entry there.
   - `[Category, Category]` holds categories. One that names a section puts the entry there; the others are tags. Settings in braces after a category, as in `Maybeboard{noDeck}`, are ignored.
   - `^Label,#colour^` is a tag with the label's name.
5. A printing at the end of what is left: `(SET) NUMBER`, or `(SET)` alone. A set is two to six letters and digits and is stored in capitals. The number is kept as written.
6. A qualifier in parentheses, where the game has them. In `fab` the pitch colours `red`, `yellow`, and `blue` tell cards of one name apart: `Sink Below (red)`.
7. What remains is the name, kept as written.

## Army games

The games read as points lists are `swl` and `wh40k`.

**Headers.** A header is a line that ends in a colon, a line with letters and no lower-case letter or digit, or a line wrapped in single plus signs, as in `+ HQ +`. The header's name, folded to lower case, is the section. Until the first header the section is `main`.

**Before the first header.** If the text has a header, the lines before the first one describe the army. The first of them is the title, and the rest are ignored.

**Ignored lines.** A line wrapped in double plus signs, and a line that starts with `Exported with` or `Created with`.

**Units.** A unit's line may start with a bullet (`•`, `◦`, `-`, `*`, or `.`), then a count, then a name, then its points in parentheses or brackets: `(175)`, `(80 points)`, `[100pts]`, `[2,000pts]`. Options may follow a colon, separated by commas, each with a count and its own points if it has them. A total after an equals sign is ignored.

```
- 2× Stormtroopers (44): DLT-19 Stormtrooper (24) = 136
```

**Options beneath a unit.** A bulleted line belongs to the unit above it when it is indented further than the unit, or when the unit had no bullet. Options of options are kept as options of the unit. An option line that has options of its own after a colon keeps them in its name.

**Keyed lines.** A line `Key: name, name` with no points is one entry for each name, in the section named by the key. Bullets before a name are dropped.

A unit with a count of zero is left out with its options.

## What the parser does not do

- It does not decode a deck code, such as the one a client's export ends with.
- It does not know the names of cards or units. `1996 World Champion` with no count is read as 1,996 copies, and a name in parentheses that looks like a set is read as a set; matching puts the second right.
- It does not check a list. A list with two hundred copies of a card is read as it is written.

## Matching entries to items

`resolve_list` takes a read list and the rows of a release: every name each item goes by, in any language, and the products a line can be pinned to. For each entry it tries, in order:

1. An identifier the host already holds for the line (`external_id`, as `<scheme>:<value>`). List text never carries one. An identifier the release does not know gives the warning `list.external_id_unknown`, and matching goes on.
2. The set and collector number, when the line has both and the product found is an item that goes by the line's name. A line that names an edition, as a row of a collection does for Flesh and Blood, names its printing whole: the product must have that edition and the line's art variation, none meaning the normal art. A printing the release lacks gives `list.printing_unknown`, and one that belongs to another item gives `list.printing_mismatch`. Both are warnings, and matching goes on by name. Several printings of one item that fit the line, such as a Flesh and Blood card id's Alpha and Unlimited printings when the line names no edition, give the warning `list.printing_ambiguous`: the line is matched to the item, with no product, and the printings are its alternatives, in order of their product ids.
3. The name. Names are compared in their folded form, so case, accents, width, typographic quotes and dashes, and extra spaces do not matter. A qualifier on the line keeps only the items that carry it.

A name that fits no item gives `list.name_unknown`. A name that fits more than one gives `list.name_ambiguous` and the alternatives, in order of their identifiers. Either way the entry stays in the list without an item.

A result of `resolve_list` carries the problems of reading first, with paths of the form `/lines/<number>`, and then its own, with paths of the form `/entries/<index>`.
