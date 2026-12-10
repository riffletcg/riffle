# riffle-core-lists

Lists: text read into entries, entries resolved against a release, a resolved list checked against a format written as data, and how far apart two lists are and how a list plays.

The crate owns no storage and has no unsafe code. `parse` needs only the text; `resolve` and `check` take the rows of a release from whoever calls them.

## Use

- `parse(game, text)` reads list text in each game's dialect into a `ListText`, with a problem for every line it could not read. The grammar is `core/contracts/list-text/grammar.md`.
- `resolve(list, names, products, release)` matches each line to an item and a printing, and lists the alternatives when more than one fits. A `Resolver` makes a release's names and products ready once, borrowed or shared, and matches any number of lists against them; `resolve` builds one and asks it once, so both give the same result. `Resolver::of_items` keeps only the rows of the items named, such as those a list can be built from.
- `check(list, document, items, market, release)` judges a resolved list against a format document (`core/contracts/format/format.schema.json`). A document the core cannot read or is too old for gives `not_checked`, never `legal`.
- `swaps(zones)` gives the swaps between every two zones; more than `MOST_ZONES` are refused with `math.too_large`.
- `shape(cards)` gives a main deck's curve and card types, and `distance(a, b)` how far apart two shapes are. Shapes of different lengths are refused with `math.out_of_range`, as Python's `math.dist` refuses them.

## Tests

The contract's vectors in `core/contracts/list-text/`, `format/`, and `measures/` run through the bindings' tests. Here, `tests/any_text.rs` feeds `parse` any text, and `tests/measures.rs` checks that the measures are symmetric. List text and format definitions are fuzz targets in `core/fuzz/`.
