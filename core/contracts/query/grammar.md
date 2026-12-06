# The search language

One language asks for items everywhere: in a search box, in a saved filter, and inside a format definition, where it says which entries a rule is about. This page says how an expression is read and what it matches; `vectors.jsonl` beside it holds an example of every rule, and where the two disagree the vectors are right.

An expression is read for a game, because each game has fields of its own. `fields.json` lists every field of every game, with the names it is written by, the column of a row it reads, and how it compares. A test holds that file equal to the parser's own list.

```
t:creature c:rg mv<=3 f:modern usd<5
```

## Structure

- Terms side by side must all match. The word `and` may be written between them.
- `or` between two runs of terms matches either. `and` binds tighter than `or`: `t:artifact or t:land c:c` is artifacts, or lands that are colourless.
- Parentheses group: `(t:artifact or t:instant) mv<=1`.
- A minus sign before a term or a group negates it: `-c:r`, `-(t:creature or t:land)`.
- The empty expression matches everything.
- Groups and negations may nest thirty-two deep.

The words `and` and `or` are read in any case. To search for either as a word, put it in quotation marks.

## Terms

A term is a field, an operator, and a value: `mv<=3`. The operators are `:`, `=`, `!=`, `<`, `<=`, `>`, and `>=`.

A value runs to the next space or parenthesis. A value in double quotation marks may hold spaces and parentheses: `o:"any target"`.

A word with no field is part of a name: `bolt` is `name:bolt`. An exclamation mark before a word or a quoted phrase asks for the whole name: `!"sol ring"`.

## How each kind of field compares

| Kind | `:` | Other operators |
| --- | --- | --- |
| text | The value is found inside the text. | `=` is the whole text and `!=` is not the whole text. No ordering. |
| keyword | The value is one of the field's words. | `=` is the same as `:`, and `!=` is its opposite. No ordering. |
| number | Equal. | All, in numeric order. |
| ordered | Equal. | All, in the order the field gives its values, such as rarity from common to mythic. |
| colors | The item has at least these colours. For a field marked `within`, such as identity, it has no colour outside them. | `=` is exactly these, `<=` at most these, `>=` at least these, and `<` and `>` the same but not equal. |
| legality | The item's status in the format is one of the field's statuses. | `=` is the same as `:`. No others. |
| price | Equal. | All, compared as exact decimals. |
| date | Within the year, month, or day written. | Before, after, and their inclusive forms, against the whole span written. |

Text and keywords are compared in their folded form, so case, accents, width, and typographic quotes do not matter. A field that holds several texts, such as an item's names in every language, matches if any of them does.

**Colours.** A value is letters, as in `c:ur`, or one colour's name, as in `c:red`. `c` or `colorless` is no colour, and `c:c` asks for exactly that. `m` or `multicolor` is two or more of any.

**Legality.** `f:modern` matches an item that is legal or restricted in Modern. `f:historic@arena` asks about one market: the status the item has for that format in that market if it has one, and its status for the format otherwise. `banned:` and `restricted:` ask for those statuses.

**Prices.** The value is a decimal with at most six places after the point. The currency is the field: `usd`, `eur`, or `tix`.

**Dates.** A value is `2016`, `2016-11`, or `2016-11-11`.

**A value the row lacks.** A term about a column the row does not have does not match, whatever the operator, except `!=`, which does.

## Errors

A search that cannot be read gives no matches and one or more errors. Each error has a code, the parameters of its message, and a span: where in the text it is, counted in Unicode scalar values from zero, the end not included.

Errors about fields and values are all reported together: a field the game does not have (`query.unknown_field`), a field with no value (`query.missing_value`), an operator the field's kind does not take (`query.operator_not_allowed`), and a value that is not a number, a date, or one of the field's values (`query.not_a_number`, `query.not_a_date`, `query.unknown_value`).

An error in the structure is reported alone, because nothing after it can be trusted: a quotation mark or a parenthesis left open (`query.unclosed_quote`, `query.unclosed_group`), a closing parenthesis with no opening one (`query.unexpected_close`), nothing where a term must be (`query.missing_term`), and nesting too deep (`query.too_deep`).

## Rows

The evaluator owns no storage. Whoever calls it brings rows: an identifier and a map from column names to values. A value is a string, a number, a list of strings, or a map of strings, as in:

```json
{"id": "sol-ring", "fields": {"name": "Sol Ring", "mana_value": 1, "colors": [], "legalities": {"commander": "legal", "vintage": "restricted"}, "prices": {"usd": "1.25"}}}
```

Legalities are keyed by format, or by `format@market` for a status that holds in one market. Prices are decimal strings keyed by currency. Dates are `YYYY-MM-DD`.

Inside a format definition, each entry's row also has `section`, the entry's section and every section above it, and `count`.
