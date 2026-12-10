# Pairings

An event's standings, the pairing of its next round, and each player's chance of making its cut, each by the game's scoring, and the plan each game's rules recommend. `vectors.jsonl` holds the vectors for all of them; the core's README for the pairings crate gives the pairing rule.

## Each game's scoring

`scoring(game)` gives the scoring the game's publisher sets, which standings, pairing, and the odds all read, so they always agree. The website, the service, and the apps ask for it rather than keeping a copy.

| | Magic (`mtg`) | Flesh and Blood (`fab`) |
| --- | --- | --- |
| Source | [Magic Tournament Rules, appendix C](https://blogs.magicjudges.org/rules/mtr-appendix-c/) | [Tournament Rules and Policy, appendix A.4](https://rules.fabtcg.com/en/trp/appendix/) |
| Match won, drawn, bye | 3, 1, 3 | 1, 0, 1 |
| A bye | a match played, won two games to none | a round not played |
| Tiebreakers | `opponents_match_win`, `game_win`, `opponents_game_win`, each from 0.33 | `cumulative_match_points`, `match_loss`, `opponents_match_loss`, `opponents_cumulative_match_points`, `random` |

Players are ranked by points, then by each tiebreaker in turn, each read to nine decimal places. Players level on points and every tiebreaker share a place and are listed by id. Each `standing` carries its place and its value of each tiebreaker.

A table records the games each player won and the games drawn (`drawn_games`, unfinished games among them). A player's tables are given in the order of the rounds, so their first table is their first round; cumulative match points read that order.

The `random` tiebreaker gives each player a number from 0 up to 1: SplitMix64's output function over the FNV-1a hash of the player's id, exclusive-or the seed repeated in both halves of 64 bits, its top 53 bits over 2^53. A host passes the same seed for an event every time, such as the first 32 bits of its id, so every reader sees the same order.

`recommended_plan(game, players, draft_playoff)` gives the Swiss rounds and top cut each game's table recommends: the [MTR's appendix E](https://blogs.magicjudges.org/rules/mtr-appendix-e/) for Magic, where an event of 9 to 16 players that drafts again for its play-off takes 4 rounds and a top 8, and the single-day table of the TRP's appendix A.2 for Flesh and Blood. Neither table plans Swiss for Magic's smallest events, which it plays as single elimination, so 2 to 4 players are planned as 2 rounds and 5 to 8 as 3, with no cut. Past Flesh and Blood's last row, 736 players, the last row holds. An organiser may change either number.

## Chances of making the cut

`cut_odds` takes the players still in the event, every table played and in progress, and a projection: the game's scoring, the Swiss rounds still to play (the round in progress among them), the size of the cut, the chances of a win, a draw, and a loss, the player whose chances after each result of this round are wanted, and the number of runs and their seed.

What the projection assumes:

- A table of two players whose result is not recorded is a match of the round in progress. Each later round is paired by the crate's rule, with players ranked as the standings rank them, a `random` tiebreaker's numbers drawn from the projection's seed.
- Every match is decided by the same chances of a win, a draw, and a loss, read from the table's first player, who is the higher ranked in a round the core paired. With no chances given, a win and a loss are even and a draw never happens.
- A match won counts as two games to none, a match drawn as no games (as a draw both players agree to is recorded), and a bye as a match won two games to none.
- A player left out of the players given has left the event: they are paired no more, but still count as an opponent.
- After the last round, players are ranked by points, then by each tiebreaker in turn, each read to nine decimal places, but for `random`, which is not read. Players still equal at the edge of the cut share the places left in it evenly, which is what a random draw for those places gives on average.

The tiebreakers are data, so one function serves every game. Each has a floor that raises each share it reads. A match played counts a bye only where the scoring says a bye is played (`bye_is_played`), as a match won two games to none.

| Tiebreaker | What it is |
| --- | --- |
| `opponents_match_win` | The mean of the opponents' match-win shares, one for each match against them. A match-win share is a player's points over the points for winning every match they played. |
| `game_win` | The player's own game-win share: three game points for each game won and one for each drawn, over three for each game played. |
| `opponents_game_win` | The mean of the opponents' game-win shares. |
| `opponents_opponents_match_win` | The mean of the opponents' own `opponents_match_win`. |
| `cumulative_match_points` | Over the event's completed rounds 1 to R, the sum of 2^R − 2^(r−1) for each round r the player won, a bye among them, over that sum for every round: 1 for a win every round, and an early win counts for more. |
| `match_loss` | The share of the matches played that the player lost; a draw is not a loss. Lower is better. |
| `opponents_match_loss` | The mean of the opponents' match-loss shares. Lower is better. |
| `opponents_cumulative_match_points` | The mean of the opponents' cumulative match points. |
| `random` | The player's number drawn from the seed. |

A player who has met no one has the floor for a tiebreaker over opponents. The TRP defines neither of its opponents' measures further than its names, so they are read as Magic's are: a mean over each match played, a bye having no opponent.

## Method

When ten matches or fewer are left, every one of their outcomes (3^10, or 59,049, at most) is counted with its chance, and `method` is `exact`. Otherwise the event is played out `runs` times, from 2 to 100,000; each run's matches are decided by a SplitMix64 stream started from the seed and the run's number, `method` is `monte_carlo`, and each chance is the mean over the runs, with its standard error. The asked player's chances after each result use the same runs with only that match's result changed. Both methods use only IEEE 754 arithmetic in a fixed order, so the same seed gives the same bytes on every host, which the vectors check in every binding.
