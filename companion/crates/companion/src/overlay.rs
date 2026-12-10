//! What the overlay shows over a client while a game or a draft is under way.
//!
//! It shows only what the game has already shown the person: their own deck with the
//! chance of having drawn each card by now, the cards the opponent has revealed, and in a
//! draft the pack in front of them and what they took. The chances are the core's exact
//! ones, the same as the draw calculator's.
//!
//! Whether anything may be shown is the publisher's to say. Where a client's permissions
//! do not allow it there is no overlay at all; where they do, the person's tournament
//! mode hides it, and so does an event the permissions name. A guess at the rest of the
//! opponent's deck needs the publisher's leave of its own.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use riffle_core_api::{GameLog, LoggedGame, LoggedPick, saturate};
use riffle_core_math::{cards_seen, draw};
use serde::Serialize;

use crate::catalog::{Catalog, Named, named};
use crate::permissions;

/// The cards a player of Magic begins a game with.
const OPENING_HAND: u32 = 7;

/// The most cards a guess at the opponent's deck names.
const GUESSED: usize = 10;

/// What is under way in a client, as far as its log says.
#[derive(Clone, Debug, PartialEq)]
pub enum Live {
    Game {
        match_id: String,
        event: Option<String>,
        game: LoggedGame,
    },
    Draft {
        event: String,
        pick: LoggedPick,
        taken: Vec<u32>,
    },
}

impl Live {
    fn event(&self) -> &str {
        match self {
            Self::Game { event, .. } => event.as_deref().unwrap_or_default(),
            Self::Draft { event, .. } => event,
        }
    }
}

/// What a log's last match or draft says is under way: a match with no result yet, or a
/// pack that was shown and not yet picked from.
pub fn live(log: &GameLog) -> Option<Live> {
    let game = log
        .matches
        .last()
        .filter(|played| played.won.is_none())
        .and_then(|played| {
            Some(Live::Game {
                match_id: played.match_id.clone(),
                event: played.event.clone(),
                game: played.games.last()?.clone(),
            })
        });
    let draft = || {
        let draft = log.drafts.last()?;
        let pick = draft.picks.last()?;
        let waiting = pick.picked.is_empty() && !pick.shown.is_empty();
        waiting.then(|| Live::Draft {
            event: draft.event.clone(),
            pick: pick.clone(),
            taken: draft
                .picks
                .iter()
                .flat_map(|pick| pick.picked.clone())
                .collect(),
        })
    };
    game.or_else(draft)
}

/// One card of the person's deck.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DeckLine {
    #[serde(flatten)]
    pub card: Named,
    pub copies: u32,
    /// The chance that at least one copy is among the cards seen so far.
    pub seen_by_now: Option<f64>,
}

/// What the overlay window holds.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Overlay {
    /// The client's publisher has not allowed anything to be shown during play.
    Forbidden,
    /// The person turned every overlay off.
    TournamentMode,
    /// Nothing may be shown in the event being played.
    ForbiddenEvent,
    /// Nothing is being played.
    Idle,
    Game {
        game: u32,
        turn: Option<u32>,
        on_the_play: Option<bool>,
        /// How many of their own cards the person has seen: the opening hand and a draw
        /// for each of their turns.
        cards_seen: u32,
        deck: Vec<DeckLine>,
        opponent: Vec<Named>,
    },
    Draft {
        pack: u32,
        pick: u32,
        shown: Vec<Named>,
        taken: Vec<Named>,
    },
}

impl Overlay {
    /// Whether there is anything for a window to show.
    pub fn shows(&self) -> bool {
        matches!(self, Self::Game { .. } | Self::Draft { .. })
    }
}

/// A client counts both players' turns as one run; a player's own turns are every other
/// one, beginning with the first for whoever plays first.
fn own_turns(turn: u32, on_the_play: bool) -> u32 {
    if on_the_play {
        turn.div_ceil(2)
    } else {
        turn / 2
    }
}

fn game(game: &LoggedGame, catalog: Option<&Catalog>) -> Overlay {
    let main = game.deck.as_ref().map_or(&[][..], |deck| &deck.main[..]);
    let size: u32 = main.iter().map(|card| card.count).sum();
    let seen = match (game.turns, game.on_the_play) {
        (Some(turn), Some(first)) => cards_seen(OPENING_HAND, own_turns(turn, first), first),
        _ => OPENING_HAND,
    };
    let seen = seen.min(size);
    let line = |card: &riffle_core_api::CardCount| DeckLine {
        card: named(catalog, card.card),
        copies: card.count,
        seen_by_now: draw(size, card.count, seen, 1)
            .at_least
            .map(|odds| odds.value),
    };
    Overlay::Game {
        game: game.number,
        turn: game.turns,
        on_the_play: game.on_the_play,
        cards_seen: seen,
        deck: main.iter().map(line).collect(),
        opponent: game
            .opponent_cards
            .iter()
            .map(|card| named(catalog, *card))
            .collect(),
    }
}

/// What the overlay holds for a client, given what its publisher allows, the person's
/// tournament mode, and what is under way.
pub fn overlay(
    allowed: &permissions::Live,
    tournament_mode: bool,
    live: Option<&Live>,
    catalog: Option<&Catalog>,
) -> Overlay {
    let names = |cards: &[u32]| cards.iter().map(|card| named(catalog, *card)).collect();
    match live {
        _ if !allowed.allowed => Overlay::Forbidden,
        _ if tournament_mode => Overlay::TournamentMode,
        None => Overlay::Idle,
        Some(live) if allowed.forbids(live.event()) => Overlay::ForbiddenEvent,
        Some(Live::Game { game: played, .. }) => game(played, catalog),
        Some(Live::Draft { pick, taken, .. }) => Overlay::Draft {
            pack: pick.pack,
            pick: pick.pick,
            shown: names(&pick.shown),
            taken: names(taken),
        },
    }
}

/// The cards each opponent showed in a match, by the match's id.
pub type Opponents = BTreeMap<String, BTreeSet<u32>>;

/// A card the opponent has not shown, and how many alike opponents did show it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Guessed {
    #[serde(flatten)]
    pub card: Named,
    pub opponents: u32,
}

/// A guess at the rest of the opponent's deck from the person's own games: the other
/// opponents met who showed any card this one has shown, and the cards they showed that
/// this one has not, the most often shown first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Guess {
    /// How many opponents met before showed a card this one has.
    pub alike: u32,
    pub cards: Vec<Guessed>,
}

/// The guess for the game under way, where the publisher allows one and nothing hides
/// the overlay.
pub fn guess(
    allowed: &permissions::Live,
    tournament_mode: bool,
    live: Option<&Live>,
    met: &Opponents,
    catalog: Option<&Catalog>,
) -> Option<Guess> {
    let shows = overlay(allowed, tournament_mode, live, catalog).shows();
    let Some(Live::Game { match_id, game, .. }) = live.filter(|_| shows) else {
        return None;
    };
    if !allowed.opponent_guess {
        return None;
    }
    let shown: BTreeSet<u32> = game.opponent_cards.iter().copied().collect();
    let alike: Vec<&BTreeSet<u32>> = met
        .iter()
        .filter(|(id, cards)| *id != match_id && !cards.is_disjoint(&shown))
        .map(|(_, cards)| cards)
        .collect();
    let mut counted: BTreeMap<u32, u32> = BTreeMap::new();
    for card in alike.iter().flat_map(|cards| cards.difference(&shown)) {
        *counted.entry(*card).or_default() += 1;
    }
    let mut cards: Vec<(u32, u32)> = counted.into_iter().collect();
    cards.sort_by_key(|(card, opponents)| (Reverse(*opponents), *card));
    let guessed = |(card, opponents)| Guessed {
        card: named(catalog, card),
        opponents,
    };
    Some(Guess {
        alike: saturate(alike.len()),
        cards: cards.into_iter().take(GUESSED).map(guessed).collect(),
    })
}

#[cfg(test)]
mod tests {
    use riffle_core_api::{CardCount, LoggedDeck};

    use super::*;

    fn allowed(forbidden_events: &[&str]) -> permissions::Live {
        permissions::Live {
            allowed: true,
            forbidden_events: forbidden_events
                .iter()
                .map(|event| (*event).to_owned())
                .collect(),
            opponent_guess: true,
        }
    }

    fn playing(turn: u32, on_the_play: bool) -> Live {
        let held = |card, count| CardCount { card, count };
        Live::Game {
            match_id: "under-way".to_owned(),
            event: Some("Traditional_Ladder".to_owned()),
            game: LoggedGame {
                number: 2,
                on_the_play: Some(on_the_play),
                won: None,
                turns: Some(turn),
                mulligans: 0,
                deck: Some(LoggedDeck {
                    event: None,
                    main: vec![held(1, 4), held(2, 56)],
                    sideboard: Vec::new(),
                    command: Vec::new(),
                    companions: Vec::new(),
                }),
                opponent_cards: vec![9],
            },
        }
    }

    #[test]
    fn nothing_is_shown_where_the_publisher_has_not_allowed_it() {
        let forbidden = permissions::Live::default();
        let shown = overlay(&forbidden, false, Some(&playing(3, true)), None);
        assert_eq!(shown, Overlay::Forbidden);
        assert!(!shown.shows());
    }

    #[test]
    fn tournament_mode_and_a_forbidden_event_hide_the_overlay() {
        let game = playing(3, true);
        assert_eq!(
            overlay(&allowed(&[]), true, Some(&game), None),
            Overlay::TournamentMode
        );
        let event = overlay(&allowed(&["Traditional"]), false, Some(&game), None);
        assert_eq!(event, Overlay::ForbiddenEvent);
        assert_eq!(overlay(&allowed(&[]), false, None, None), Overlay::Idle);
        assert!(overlay(&allowed(&["Qualifier"]), false, Some(&game), None).shows());
    }

    #[test]
    fn a_game_shows_the_deck_with_the_draw_calculators_chances_and_what_the_opponent_revealed() {
        // On the play on the client's fifth turn: the third turn of one's own, so the
        // opening seven and two draws.
        let Overlay::Game {
            cards_seen,
            deck,
            opponent,
            ..
        } = overlay(&allowed(&[]), false, Some(&playing(5, true)), None)
        else {
            panic!("a game is shown");
        };
        assert_eq!(cards_seen, 9);
        let exact = draw(60, 4, 9, 1).at_least.expect("the core's chance").value;
        assert_eq!(deck[0].seen_by_now, Some(exact));
        assert!((0.48..0.49).contains(&exact), "{exact}");
        assert_eq!((deck[0].copies, deck[1].copies), (4, 56));
        assert_eq!(
            opponent,
            [Named {
                card: 9,
                name: None
            }]
        );

        // On the draw the same turn is the second of one's own, with a draw on each.
        let Overlay::Game { cards_seen, .. } =
            overlay(&allowed(&[]), false, Some(&playing(5, false)), None)
        else {
            panic!("a game is shown");
        };
        assert_eq!(cards_seen, 9);
        assert_eq!(own_turns(4, true), 2);
        assert_eq!(own_turns(4, false), 2);
    }

    #[test]
    fn a_draft_shows_the_pack_in_front_of_the_person_and_what_they_took() {
        let waiting = Live::Draft {
            event: "QuickDraft_ABC".to_owned(),
            pick: LoggedPick {
                pack: 1,
                pick: 2,
                shown: vec![5, 6],
                picked: Vec::new(),
            },
            taken: vec![4],
        };
        let Overlay::Draft {
            pack,
            pick,
            shown,
            taken,
        } = overlay(&allowed(&[]), false, Some(&waiting), None)
        else {
            panic!("a draft is shown");
        };
        assert_eq!((pack, pick, shown.len(), taken[0].card), (1, 2, 2, 4));
    }

    #[test]
    fn the_guess_counts_what_alike_opponents_showed_that_this_one_has_not() {
        let met = |cards: &[&[u32]]| -> Opponents {
            cards
                .iter()
                .enumerate()
                .map(|(at, cards)| (at.to_string(), cards.iter().copied().collect()))
                .collect()
        };
        // The opponent under way has shown card 9. Two earlier opponents showed it too, one
        // did not, and the match under way is among those met.
        let mut opponents = met(&[&[9, 10, 11], &[9, 10], &[20, 21]]);
        opponents.insert("under-way".to_owned(), BTreeSet::from([9, 30]));
        let game = playing(3, true);
        let guess =
            guess(&allowed(&[]), false, Some(&game), &opponents, None).expect("a guess is allowed");
        assert_eq!(guess.alike, 2);
        let cards: Vec<_> = guess
            .cards
            .iter()
            .map(|guessed| (guessed.card.card, guessed.opponents))
            .collect();
        assert_eq!(cards, [(10, 2), (11, 1)]);
    }

    #[test]
    fn no_guess_is_made_without_the_publishers_leave_or_while_the_overlay_is_hidden() {
        let game = playing(3, true);
        let none = Opponents::new();
        let mut no_guess = allowed(&[]);
        no_guess.opponent_guess = false;
        assert_eq!(guess(&no_guess, false, Some(&game), &none, None), None);
        assert_eq!(guess(&allowed(&[]), true, Some(&game), &none, None), None);
        let event = allowed(&["Traditional"]);
        assert_eq!(guess(&event, false, Some(&game), &none, None), None);
        assert_eq!(guess(&allowed(&[]), false, None, &none, None), None);
    }
}
