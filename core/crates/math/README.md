# riffle-core-math

Exact probability for card games: draws, opening hands, and paying costs; the interval every share is stated with; and the win rate an archetype can expect against a field.

Every chance is a fraction of whole numbers, so it is exact, and is returned with its nearest double, found by integer arithmetic, so a native build and a WebAssembly build give the same bits. A share's interval and an expected win rate are computed by operations that are exactly rounded everywhere, in one order. Arguments that cannot be are answered with a problem, never a panic, and a deck is at most `MAX_POPULATION` cards, which bounds the time one call takes.

## Use

- `draw`, `draw_table`, and `draw_groups`: the hypergeometric distribution and its multivariate form.
- `mulligans`: the chance of keeping at each look of a mulligan rule.
- `castable`: whether a cost can be paid from the sources among the cards seen, by Hall's theorem over the cost's kinds, for every way of paying its hybrid symbols. A symbol life can pay, such as Magic's Phyrexian mana, is paid with life.
- `mana_cost`: a Magic mana cost as it is written, `{2}{W}{U/P}` or `2WW`, read into the cost `castable` takes: generic, coloured, colourless, and snow mana, hybrid and Phyrexian symbols, and X counted apart. `MANA_KINDS` lists the kinds of mana a cost names by their letters, the five colours and then colourless, and `SNOW` is the letter for mana from a snow source, so a rules engine reads a cost's kinds as the core does.
- `cards_seen`: the cards a player has seen by a turn.
- `wilson`: a share with its 95 % Wilson score interval.
- `expected_win_rate`: the match win rate an archetype can expect against a field, each matchup weighed by its opponent's share of the field and the mirror at one half, with a 95 % percentile bootstrap interval: `REPLICATES` resamplings of each matchup's matches, drawn by Mulberry32 from the fixed `SEED`, so the same matches give the same interval on every host; `bootstrap` publishes both, for a page that names them. It is the method the website used, and gives its numbers bit for bit.
- `ResampledMatchups`: an archetype's matches resampled once, and weighed against any number of fields with `expected_win_rate`, each answer the function's for the same matches and field. The resampling is nearly all the work, so a page whose reader moves the field's weights keeps one for each archetype.

## Tests

`tests/exact_values.rs` holds every function to values worked by hand or counted by listing a small deck's hands, hybrid costs among them, and to numbers at their largest. `tests/proportion.rs` checks the interval. The vectors are in `core/contracts/math/`.
