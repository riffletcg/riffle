# riffle-core-query

Riffle's search language: one parser and one evaluator.

An expression such as `t:creature c:rg mv<=3 f:modern usd<5` is read for a game with `parse`, which knows that game's fields, and is then evaluated over rows of plain data with `Query::matches`. The same expressions are the predicates of format definitions, so a list is checked with the evaluator a search uses. The crate owns no storage and has no unsafe code.

## Use

- `parse(game, text)` gives a query or the errors in the text, each with where it is. `check(game, text)` gives the errors alone.
- `SearchIndex::new(game, release, rows, names, products)` folds a game's rows of a release once, and learns each row's item from the products and each item's own name, the first of its names, from the names. It lives as long as its owner keeps it, and never changes. `search(text)` gives the rows a search matches, in the order given, with `asked`, the name the search asks for (`Query::asked_name`), or the errors in the text. `order(asked, ids)` gives the items of the rows named, each once, in the order the answer shows them. Every device searches through an index; the bindings' one-shot `search` builds one of the rows it is given and asks it once. `core/bindings/README.md` says how each host keeps one and lets it go.
- `place(asked, folded, id)` says where an item stands in the answer: those whose folded name is the name asked for first, then those whose name starts with it, then the rest, each by folded name and then by id. The service and every device order their answers by it, so one search gives one order everywhere; the grammar's last section states the rule. `order(asked, items)` sorts named items by it, as the index does.
- `Query::matches(row)` folds a row's text as it reads it, as a format's check does over a list's few rows. A host that keeps its rows and searches them many times, such as the service, folds each row once with `FoldedRow::new(row)` and matches it with `Query::matches_folded`, which gives the same answer without folding again; the index does this for its rows.
- `search_dataset(game, release, items, printings, names)` joins the three tables of a release's search dataset into the rows a search reads and the names and printings a list is matched by.
- `search_text(search, entries)` searches prose, such as a game's rules sections and rules questions, by its words: every folded word of the search must be in one of an entry's parts. It gives the entries' places in the order they are shown: those with a part that is the search, then those with a part that starts with it, then those with a part that holds every word, then the rest; within each, the entry whose earliest such part comes first, then the order given. `core/contracts/query/text.jsonl` holds the rule as vectors.
- `fields::all(game)` lists a game's fields; `core/contracts/query/fields.json` publishes them, and a test holds the two equal.

The grammar is `core/contracts/query/grammar.md`. Expressions nest at most `MAX_DEPTH` deep.

## Tests

`tests/any_text.rs` feeds the parser any text and checks that any expression answers a folded row as it answers the row. `tests/fields_contract.rs` checks the published fields, and `tests/vectors.rs` asks the contract's search vectors of one index of each game's fixture, and checks that the index orders their items as `order` does. The parser is a fuzz target, `query`, in `core/fuzz/`.

## Benchmark

`cargo bench -p riffle-core-query` times searches over a hundred thousand made-up printings on one thread, over rows as given and asked of a search index, and what building the index costs: about 0.26 s to build and 9 to 14 ms a search on an Apple M4 Max.
