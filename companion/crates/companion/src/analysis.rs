//! What a person's kept games say: how often they win, overall, by deck, by card, by
//! mulligans taken, and session by session, and how each draft's packs came back round.
//!
//! Every share is stated the way all of Riffle's estimates are: with the number it was
//! counted from, what that number counts, and a 95 % interval by the Wilson score method,
//! from the core's function, which the engine and the platform's analyses agree with. A
//! share of nothing is unknown and never zero. A match counts once for the person's record
//! and for a deck's. Going first or second, a card in the deck, and a mulligan are facts
//! about a game, so those shares count games.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use riffle_core_api::{CardCount, LoggedDraft, LoggedGame, LoggedMatch, saturate};
use riffle_core_math::wilson;
use serde::Serialize;

use crate::history::{Kept, digest};

/// A share of matches or games won.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Rate {
    pub wins: u64,
    pub n: u64,
    /// What `n` counts.
    pub unit: &'static str,
    pub value: Option<f64>,
    pub interval_low: Option<f64>,
    pub interval_high: Option<f64>,
    pub level: f64,
    pub method: String,
    pub method_version: String,
}

/// Wins among the results that are known.
#[derive(Clone, Copy, Default)]
struct Count {
    wins: u64,
    n: u64,
}

impl Count {
    fn add(&mut self, won: Option<bool>) {
        if let Some(won) = won {
            self.wins += u64::from(won);
            self.n += 1;
        }
    }

    fn rate(self, unit: &'static str) -> Rate {
        let share = wilson(self.wins, self.n);
        Rate {
            wins: self.wins,
            n: self.n,
            unit,
            value: share.value,
            interval_low: share.interval_low,
            interval_high: share.interval_high,
            level: share.level,
            method: share.method,
            method_version: share.method_version,
        }
    }
}

/// How some matches went: the matches won, and the games won going first and second.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Record {
    pub matches: Rate,
    pub on_the_play: Rate,
    pub on_the_draw: Rate,
}

/// Games won, in all and by going first or second.
#[derive(Clone, Copy, Default)]
struct Games {
    all: Count,
    first: Count,
    second: Count,
}

impl Games {
    fn add(&mut self, game: &LoggedGame) {
        self.all.add(game.won);
        match game.on_the_play {
            Some(true) => self.first.add(game.won),
            Some(false) => self.second.add(game.won),
            None => {}
        }
    }
}

fn record<'a>(matches: impl IntoIterator<Item = &'a LoggedMatch>) -> Record {
    let (mut won, mut games) = (Count::default(), Games::default());
    for played in matches {
        won.add(played.won);
        played.games.iter().for_each(|game| games.add(game));
    }
    Record {
        matches: won.rate("matches"),
        on_the_play: games.first.rate("games"),
        on_the_draw: games.second.rate("games"),
    }
}

/// The order of a list of shares: the highest lower end of the interval first, then the
/// most counted. Shares are never NaN, so their bits order them as numbers do.
fn by_lower_end(rate: &Rate) -> (Reverse<Option<u64>>, Reverse<u64>) {
    (
        Reverse(rate.interval_low.map(f64::to_bits)),
        Reverse(rate.n),
    )
}

/// How one deck did. A deck is the cards a match's first game began with, before any
/// sideboarding, and is named by a digest of them, since a log holds no name for it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DeckRecord {
    pub deck: String,
    pub main: Vec<CardCount>,
    /// When a match with it last began, in milliseconds since the start of 1970 in UTC.
    pub last_played: Option<i64>,
    #[serde(flatten)]
    pub record: Record,
}

/// How the person's matches went, in all and deck by deck.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Records {
    pub all: Record,
    /// Ranked by the lower end of each deck's interval, so that a deck with two wins in
    /// two matches does not stand above one with eighteen in twenty.
    pub decks: Vec<DeckRecord>,
}

fn first_deck(played: &LoggedMatch) -> Option<&Vec<CardCount>> {
    let deck = played.games.first()?.deck.as_ref()?;
    Some(&deck.main)
}

pub fn records(matches: &[Kept<LoggedMatch>]) -> Records {
    let mut by_deck: BTreeMap<String, Vec<&LoggedMatch>> = BTreeMap::new();
    for kept in matches {
        if let Some(main) = first_deck(&kept.what) {
            by_deck.entry(digest(main)).or_default().push(&kept.what);
        }
    }
    let deck = |(deck, played): (String, Vec<&LoggedMatch>)| DeckRecord {
        deck,
        main: first_deck(played[0]).cloned().unwrap_or_default(),
        last_played: played.iter().filter_map(|played| played.started_at).max(),
        record: record(played),
    };
    let mut decks: Vec<DeckRecord> = by_deck.into_iter().map(deck).collect();
    decks.sort_by_key(|deck| by_lower_end(&deck.record.matches));
    Records {
        all: record(matches.iter().map(|kept| &kept.what)),
        decks,
    }
}

/// How the person's games went with one card in the deck they began with: what 17lands
/// calls the games-played win rate. A log says which cards a deck held, not which were
/// drawn, so this is not the win rate when drawn.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CardRecord {
    pub card: u32,
    pub games: Rate,
}

/// Every card of the person's decks, each with the games it was in the deck for, ranked by
/// the lower end of its interval.
pub fn cards(matches: &[Kept<LoggedMatch>]) -> Vec<CardRecord> {
    let mut by_card: BTreeMap<u32, Count> = BTreeMap::new();
    let games = matches.iter().flat_map(|kept| &kept.what.games);
    for game in games {
        let main = game.deck.iter().flat_map(|deck| &deck.main);
        for card in main {
            by_card.entry(card.card).or_default().add(game.won);
        }
    }
    let card = |(card, count): (u32, Count)| CardRecord {
        card,
        games: count.rate("games"),
    };
    let mut cards: Vec<CardRecord> = by_card.into_iter().map(card).collect();
    cards.sort_by_key(|card| by_lower_end(&card.games));
    cards
}

/// The most mulligans told apart: games with this many or more are counted together.
const MULLIGANS: u32 = 2;

/// How games went after a number of mulligans, in all and by going first or second.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MulliganRecord {
    pub mulligans: u32,
    /// Whether the row also counts games with more mulligans than `mulligans`.
    pub or_more: bool,
    pub games: Rate,
    pub on_the_play: Rate,
    pub on_the_draw: Rate,
}

/// Games won after keeping the first hand, after one mulligan, and after two or more.
pub fn mulligans(matches: &[Kept<LoggedMatch>]) -> Vec<MulliganRecord> {
    let mut taken = [Games::default(); MULLIGANS as usize + 1];
    for game in matches.iter().flat_map(|kept| &kept.what.games) {
        taken[game.mulligans.min(MULLIGANS) as usize].add(game);
    }
    let row = |(mulligans, games): (u32, Games)| MulliganRecord {
        mulligans,
        or_more: mulligans == MULLIGANS,
        games: games.all.rate("games"),
        on_the_play: games.first.rate("games"),
        on_the_draw: games.second.rate("games"),
    };
    (0..).zip(taken).map(row).collect()
}

/// The longest wait between one match's start and the next's within one session, in
/// milliseconds: two hours, a guess at the break that ends a sitting.
pub const SESSION_GAP: i64 = 2 * 60 * 60 * 1000;

/// A run of wins or of losses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Streak {
    pub won: bool,
    pub matches: u32,
}

/// One sitting: matches each begun within [`SESSION_GAP`] of the one before.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Session {
    /// When its first and its last match began.
    pub began: i64,
    pub last_began: i64,
    pub matches: Rate,
    pub games: u32,
    pub longest_wins: u32,
    pub longest_losses: u32,
    /// How its finished matches ended: the run its last match was part of.
    pub streak: Option<Streak>,
}

fn session(played: &[&LoggedMatch]) -> Session {
    let (mut won, mut streak, mut longest) = (Count::default(), None::<Streak>, [0, 0]);
    for result in played.iter().filter_map(|played| played.won) {
        won.add(Some(result));
        let matches = match streak {
            Some(run) if run.won == result => run.matches + 1,
            _ => 1,
        };
        streak = Some(Streak {
            won: result,
            matches,
        });
        let side = &mut longest[usize::from(result)];
        *side = (*side).max(matches);
    }
    let began = |played: &&LoggedMatch| played.started_at.unwrap_or_default();
    Session {
        began: played.first().map(began).unwrap_or_default(),
        last_began: played.last().map(began).unwrap_or_default(),
        matches: won.rate("matches"),
        games: saturate(
            played
                .iter()
                .map(|played| played.games.len())
                .sum::<usize>(),
        ),
        longest_wins: longest[1],
        longest_losses: longest[0],
        streak,
    }
}

/// The person's sittings, the newest first. A match whose start the log does not give
/// belongs to none.
pub fn sessions(matches: &[Kept<LoggedMatch>]) -> Vec<Session> {
    let mut dated: Vec<&LoggedMatch> = matches
        .iter()
        .map(|kept| &kept.what)
        .filter(|played| played.started_at.is_some())
        .collect();
    dated.sort_by_key(|played| played.started_at);
    let apart = |earlier: &&LoggedMatch, later: &&LoggedMatch| {
        later.started_at.unwrap_or_default() - earlier.started_at.unwrap_or_default() <= SESSION_GAP
    };
    let mut sessions: Vec<Session> = dated.chunk_by(apart).map(session).collect();
    sessions.reverse();
    sessions
}

/// A pack of a draft that came back round to the person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Lap {
    pub pack: u32,
    /// The pick at which the person first saw the pack, and the pick at which it came
    /// back.
    pub seen_at: u32,
    pub back_at: u32,
    /// The cards that came back, which are those shown at `back_at`.
    pub wheeled: Vec<u32>,
    /// The cards the other drafters took from it in between: what they wanted.
    pub taken_by_others: Vec<u32>,
}

/// The cards of one list that are not in another, each copy counted.
fn without(cards: &[u32], gone: &[u32]) -> Option<Vec<u32>> {
    let mut left = cards.to_vec();
    for card in gone {
        let at = left.iter().position(|left| left == card)?;
        left.swap_remove(at);
    }
    left.sort_unstable();
    Some(left)
}

/// Every pack of a draft that came back round, found from what was shown: a pack shown at
/// a later pick of the same round is the one shown earlier when it holds only cards that
/// were left in that one, fewer by one for each pick between. A log that leaves out what
/// was shown finds no lap.
pub fn laps(draft: &LoggedDraft) -> Vec<Lap> {
    let mut laps = Vec::new();
    for (at, later) in draft.picks.iter().enumerate() {
        let earlier = draft.picks[..at].iter().rev().find_map(|earlier| {
            let between = later.pick.checked_sub(earlier.pick)? as usize;
            let left = without(&earlier.shown, &earlier.picked)?;
            let taken = without(&left, &later.shown)?;
            let same = earlier.pack == later.pack
                && !later.shown.is_empty()
                && earlier.shown.len() == later.shown.len() + between;
            same.then_some((earlier, taken))
        });
        if let Some((earlier, taken_by_others)) = earlier {
            let mut wheeled = later.shown.clone();
            wheeled.sort_unstable();
            laps.push(Lap {
                pack: later.pack,
                seen_at: earlier.pick,
                back_at: later.pick,
                wheeled,
                taken_by_others,
            });
        }
    }
    laps
}

#[cfg(test)]
mod tests {
    use riffle_core_api::{LoggedDeck, LoggedGame};

    use super::*;
    use crate::clients::Client;

    fn game(number: u32, deck: u32, on_the_play: bool, won: Option<bool>) -> LoggedGame {
        let main = vec![CardCount {
            card: deck,
            count: 60,
        }];
        LoggedGame {
            deck: Some(LoggedDeck {
                event: None,
                main,
                sideboard: Vec::new(),
                command: Vec::new(),
                companions: Vec::new(),
            }),
            ..bare(number, on_the_play, won)
        }
    }

    fn bare(number: u32, on_the_play: bool, won: Option<bool>) -> LoggedGame {
        LoggedGame {
            number,
            on_the_play: Some(on_the_play),
            won,
            turns: None,
            mulligans: 0,
            deck: None,
            opponent_cards: Vec::new(),
        }
    }

    fn played(id: u32, won: Option<bool>, games: Vec<LoggedGame>) -> Kept<LoggedMatch> {
        Kept {
            client: Client::Arena,
            seen_at: 0,
            core_version: String::new(),
            client_version: None,
            what: LoggedMatch {
                match_id: id.to_string(),
                event: None,
                started_at: Some(i64::from(id)),
                won,
                games,
            },
        }
    }

    #[test]
    fn a_share_carries_its_count_its_unit_and_its_wilson_interval() {
        let mut count = Count::default();
        [
            true, true, true, false, false, false, false, false, false, false,
        ]
        .into_iter()
        .for_each(|won| count.add(Some(won)));
        let rate = count.rate("matches");
        assert_eq!((rate.wins, rate.n, rate.unit), (3, 10, "matches"));
        assert_eq!((rate.method.as_str(), rate.level), ("wilson", 0.95));
        // Three of ten, as the platform and the engine state it.
        assert_eq!(rate.value, Some(0.3));
        assert_eq!(rate.interval_low, Some(0.107_791_267_406_301_07));
        assert_eq!(rate.interval_high, Some(0.603_221_852_538_854_5));
    }

    #[test]
    fn no_games_is_an_unknown_share_and_never_zero() {
        let none = records(&[]);
        assert_eq!((none.all.matches.n, none.all.matches.value), (0, None));
        assert_eq!(none.all.on_the_play.interval_low, None);
        assert!(none.decks.is_empty());
    }

    #[test]
    fn matches_count_for_the_record_and_games_for_going_first_or_second() {
        let matches = [
            played(
                1,
                Some(true),
                vec![game(1, 7, true, Some(true)), game(2, 7, false, Some(true))],
            ),
            played(
                2,
                Some(false),
                vec![
                    game(1, 7, false, Some(false)),
                    game(2, 7, true, Some(true)),
                    game(3, 7, false, Some(false)),
                ],
            ),
            // A match that is not over counts for nothing yet, but its finished game does.
            played(
                3,
                None,
                vec![game(1, 7, true, Some(false)), game(2, 7, true, None)],
            ),
        ];
        let all = records(&matches).all;
        assert_eq!(
            (all.matches.wins, all.matches.n, all.matches.unit),
            (1, 2, "matches")
        );
        assert_eq!((all.on_the_play.wins, all.on_the_play.n), (2, 3));
        assert_eq!((all.on_the_draw.wins, all.on_the_draw.n), (1, 3));
        assert_eq!(all.on_the_draw.unit, "games");
    }

    #[test]
    fn decks_are_told_apart_by_their_first_games_cards_and_ranked_by_the_lower_bound() {
        let mut matches = vec![
            played(1, Some(true), vec![game(1, 7, true, Some(true))]),
            played(2, Some(true), vec![game(1, 7, true, Some(true))]),
        ];
        // Eighteen of twenty with another deck, sideboarded into the first deck's cards
        // for a second game, which does not make it the first deck.
        for id in 3..23 {
            let won = Some(id < 21);
            matches.push(played(
                id,
                won,
                vec![game(1, 8, true, won), game(2, 7, false, won)],
            ));
        }
        let decks = records(&matches).decks;
        let shown: Vec<_> = decks
            .iter()
            .map(|deck| {
                (
                    deck.main[0].card,
                    deck.record.matches.wins,
                    deck.record.matches.n,
                )
            })
            .collect();
        assert_eq!(shown, [(8, 18, 20), (7, 2, 2)]);
        assert_eq!(decks[0].last_played, Some(22));
        assert_ne!(decks[0].deck, decks[1].deck);
    }

    #[test]
    fn a_card_counts_the_games_it_was_in_the_deck_for() {
        let mut both = game(1, 7, true, Some(true));
        if let Some(deck) = &mut both.deck {
            deck.main.push(CardCount { card: 9, count: 1 });
        }
        let matches = [
            played(1, Some(true), vec![both, game(2, 7, false, Some(false))]),
            played(2, None, vec![game(1, 7, true, None)]),
        ];
        let shown: Vec<_> = cards(&matches)
            .iter()
            .map(|card| (card.card, card.games.wins, card.games.n, card.games.unit))
            .collect();
        // Card 7 is in three games, but the last has no result yet. One win in one game
        // has the higher lower end, so card 9 comes first.
        assert_eq!(shown, [(9, 1, 1, "games"), (7, 1, 2, "games")]);
    }

    #[test]
    fn games_are_told_apart_by_the_mulligans_taken_and_by_going_first() {
        let taken = |mulligans, on_the_play, won| LoggedGame {
            mulligans,
            ..bare(1, on_the_play, Some(won))
        };
        let matches = [played(
            1,
            Some(true),
            vec![
                taken(0, true, true),
                taken(1, false, false),
                taken(2, true, true),
                taken(4, false, false),
            ],
        )];
        let rows = mulligans(&matches);
        let shown: Vec<_> = rows
            .iter()
            .map(|row| (row.mulligans, row.or_more, row.games.wins, row.games.n))
            .collect();
        assert_eq!(shown, [(0, false, 1, 1), (1, false, 0, 1), (2, true, 1, 2)]);
        assert_eq!((rows[2].on_the_play.n, rows[2].on_the_draw.n), (1, 1));
        assert_eq!(rows[1].on_the_play.value, None);
    }

    #[test]
    fn a_session_ends_after_a_long_break_and_says_its_streaks() {
        let at = |id: u32, hours: i64, won| {
            let mut kept = played(id, won, vec![bare(1, true, won)]);
            kept.what.started_at = Some(hours * 3_600_000);
            kept
        };
        let matches = [
            at(1, 0, Some(true)),
            at(2, 1, Some(true)),
            at(3, 2, Some(false)),
            at(4, 3, Some(true)),
            // Five hours later, a new sitting: a loss and a match under way.
            at(5, 8, Some(false)),
            at(6, 9, None),
        ];
        let sessions = sessions(&matches);
        assert_eq!(sessions.len(), 2);
        let (last, first) = (&sessions[0], &sessions[1]);
        assert_eq!(
            (first.matches.wins, first.matches.n, first.games),
            (3, 4, 4)
        );
        assert_eq!((first.longest_wins, first.longest_losses), (2, 1));
        assert_eq!(
            first.streak,
            Some(Streak {
                won: true,
                matches: 1
            })
        );
        assert_eq!((first.began, first.last_began), (0, 3 * 3_600_000));
        assert_eq!((last.matches.n, last.games, last.longest_wins), (1, 2, 0));
        assert_eq!(
            last.streak,
            Some(Streak {
                won: false,
                matches: 1
            })
        );
    }

    #[test]
    fn a_pack_that_comes_back_round_says_what_wheeled_and_what_others_took() {
        let pick = |pick, shown: &[u32], picked: u32| riffle_core_api::LoggedPick {
            pack: 1,
            pick,
            shown: shown.to_vec(),
            picked: vec![picked],
        };
        // Three drafters: the pack of six seen at pick 1 comes back at pick 4 with three
        // cards, after the person took 1 and the others took 2 and 6.
        let draft = LoggedDraft {
            event: "Made_Up".to_owned(),
            picks: vec![
                pick(1, &[1, 2, 3, 4, 5, 6], 1),
                pick(2, &[11, 12, 13, 14, 15], 11),
                pick(3, &[21, 22, 23, 24], 21),
                pick(4, &[5, 3, 4], 3),
                pick(5, &[12, 13], 12),
            ],
        };
        let laps = laps(&draft);
        assert_eq!(
            laps[0],
            Lap {
                pack: 1,
                seen_at: 1,
                back_at: 4,
                wheeled: vec![3, 4, 5],
                taken_by_others: vec![2, 6],
            }
        );
        assert_eq!((laps[1].seen_at, laps[1].back_at), (2, 5));
        assert_eq!(laps[1].taken_by_others, [14, 15]);
        assert_eq!(laps.len(), 2);

        // Without what was shown, nothing can be found.
        let blind = LoggedDraft {
            event: "Made_Up".to_owned(),
            picks: vec![pick(1, &[], 1), pick(4, &[], 3)],
        };
        assert!(super::laps(&blind).is_empty());
    }
}
