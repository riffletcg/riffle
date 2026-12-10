# riffle-core-imports

Readers for the files and logs that other programs write, turned into the core's plain data.

## Magic: The Gathering Arena

`mtg::arena::parse(bytes)` reads Arena's `Player.log` into a `GameLog`: the matches and games, the decks submitted, draft picks, rank readings, and the inventory. It never fails: a line it cannot read is counted in `unknown`, and a log written with detailed logs off gives the `imports.detailed_logs_off` warning. What it reads and why is in `core/contracts/imports/arena/README.md`, with a sample log and the result it must give.

## Tests

`tests/arena.rs` reads the sample and checks the result against the contract's, and feeds the reader any bytes. The reader is also a fuzz target, `arena_log`, in `core/fuzz/`.
