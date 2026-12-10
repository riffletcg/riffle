# riffle-core-pairings

An event's standings, its next round paired by the Swiss system, and each player's chance of making its cut. The service's events and every app pair a round with the same rule, and the website projects an event's cut with it (decision 11 keeps both in the core).

## Scoring

Each game's scoring is one record here (`scoring`), which standings, pairing, and the odds all read: Magic's from the Magic Tournament Rules' appendix C, and Flesh and Blood's from Legend Story Studios' Tournament Rules and Policy, appendix A.4. `recommended_plan` gives the Swiss rounds and top cut each game's rules recommend for a number of players. `core/contracts/pairings/README.md` gives both in full.

## The rule

Players are ranked by points, then by each of the game's tiebreakers in turn. Players still level share a place and are listed by id; Flesh and Blood's last tiebreaker is a number drawn for each player from the event's seed.

A round pairs no two players who have met, whenever that can be done. Each player, from the top, is paired with the nearest player below them whom they have not met and with whom everyone left can still be paired without a rematch. With an odd number of players the bye goes to the lowest ranked who has not had one, and without whom the rest can be so paired.

When no round without a rematch exists, or finding one would take more than `SEARCH` tries, each player is paired with the next below them they have not met, or with the next one regardless, so a round of any size is paired at once.

## Chances of making the cut

`cut_odds` plays out an event's remaining rounds from its tables, the played ones and those in progress, and gives each player's chance of making the cut. For a player about to play, it also gives the chance after a win, a draw (such as one both players agree to), and a loss this round, so a player can see whether a draw is safe.

The game's scoring is data: the points for a win, a draw, and a bye, and its tiebreakers in order, each with its floor (Magic's opponents' match-win share with a floor of 0.33, or Pokémon's resistance with 0.25, for example). Later rounds are paired by the rule above, ranked as the standings rank players. Every match is decided by the same chances of a win, a draw, and a loss, which default to even with no draws.

When ten matches or fewer are left (`EXACT`), every outcome is counted and the chances are exact. Otherwise the event is played out a given number of runs, at most `RUNS`, from a seed, by SplitMix64 streams, and each chance comes with its standard error. Both use only IEEE 754 arithmetic in a fixed order, so a seed gives the same answer on every host. `core/contracts/pairings/README.md` gives every assumption.

## Tests

`src/tally.rs` checks cumulative match points against sums worked by hand, and `src/scoring.rs` each game's points and plans. `tests/rounds.rs` checks that everyone is paired once and only the odd player out has a bye, and that no two players meet again whenever a round can avoid it, against every pairing tried by brute force. `tests/cut.rs` checks small events whose chances were worked by hand, among them one where a draw puts both leaders in the cut, that an estimate is the same for a seed and near the true chance, and that every event's chances add up to the places in the cut. The vectors are in `core/contracts/pairings/`.
