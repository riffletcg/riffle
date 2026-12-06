# Magic: The Gathering Arena's log

What the core reads from the log Arena writes on a person's computer (`Player.log`), and the sample the tests read. The reader is `riffle_core_imports::mtg::arena::parse`, exported as `parse_arena_log`. Its result is a `game_log` of `results/schema.json`.

The reader takes the file's bytes. It does not find the file, watch it, or send anything anywhere; those are the work of whatever calls it.

## What is read

| From the log | Into |
| --- | --- |
| A match beginning and ending, with its event | `matches`: the match's id, its event, when it began, and whether the person won |
| A game's states | A match's `games`: its number, who played first, the turns, the person's mulligans, the deck submitted for it, whether the person won, and the opponent's cards that were seen |
| A deck submitted to an event | `decks` |
| A draft's packs and picks, against bots and against players | `drafts`: each pick's pack and number, counted from one, what was shown where the log says, and what was taken |
| The person's rank | `ranks`: one reading for each ladder |
| The person's inventory and collection | `inventories`: every whole-number counter under the client's own name for it, and the cards owned |
| The client's version | `client_version` |

A card is the client's own number for it. A time is in milliseconds since the start of 1970 in UTC.

## What is left out

Nothing in a result names an account, a player, or a computer: no screen name, no account or persona id, no token, and no path. The opponent is not named in any form. The crate's tests read the sample, which holds such values, and check that none of them is in the result.

## What is not understood

A log is mostly lines the reader has no use for. `lines` counts the log's lines that are not blank. `unknown` counts the messages between the client and its servers that the reader did not know or could not read: a labelled call or answer, or a line that is one JSON object. An unknown message is never an error, and a log cut off in the middle of a message is read up to the cut.

When Arena's detailed logs are turned off the log holds almost nothing to read, and the result carries the warning `imports.detailed_logs_off`.

## The sample

`sample.log` was written by hand for the tests, in the form of a log: one best-of-three match, a draft against bots and a pick in a draft against players, two rank readings, two inventory snapshots, a deck submission, and four messages the reader does not know. Every name, id, token, and card number in it is made up, and it is no record of any game or account.

`sample.json` is what the reader gives for it, without its stamp. It is filled in from the code like a vector's `expected` (see the README one folder up).

The reader was written from published descriptions of the log's messages. It has not been run against a log from a current client, and Arena changes its messages without notice, so the sample says what the reader does and not what Arena writes today.
