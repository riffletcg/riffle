//! What a person's kept games say about how often they win.
//!
//! Every share is stated the way all of Riffle's estimates are: with the number it was
//! counted from, what that number counts, and a 95 % interval by the Wilson score method,
//! from the core's function, which the engine and the platform's analyses agree with. A share of nothing is unknown and never zero.
//! A match counts once for the person's record and for a deck's. Going first or second is
//! a fact about a game, so those shares count games.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use riffle_core_api::{CardCount, LoggedMatch};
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

fn record<'a>(matches: impl IntoIterator<Item = &'a LoggedMatch>) -> Record {
    let (mut won, mut first, mut second) = (Count::default(), Count::default(), Count::default());
    for played in matches {
        won.add(played.won);
        for game in &played.games {
            match game.on_the_play {
                Some(true) => first.add(game.won),
                Some(false) => second.add(game.won),
                None => {}
            }
        }
    }
    Record {
        matches: won.rate("matches"),
        on_the_play: first.rate("games"),
        on_the_draw: second.rate("games"),
    }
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
    // Shares are never NaN, so their bits order them as numbers do.
    let rank = |deck: &DeckRecord| {
        let low = deck.record.matches.interval_low.map(f64::to_bits);
        (Reverse(low), Reverse(deck.record.matches.n))
    };
    decks.sort_by_key(rank);
    Records {
        all: record(matches.iter().map(|kept| &kept.what)),
        decks,
    }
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
            number,
            on_the_play: Some(on_the_play),
            won,
            turns: None,
            mulligans: 0,
            deck: Some(LoggedDeck {
                event: None,
                main,
                sideboard: Vec::new(),
                command: Vec::new(),
                companions: Vec::new(),
            }),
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
}
