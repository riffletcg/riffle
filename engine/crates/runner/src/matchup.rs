//! Matchups: two to four decks played against each other under the full rules, each seat
//! by a stated policy: one of the engine's own, or the game's goldfish pilot.
//!
//! The run reports the share of games each deck won, the share drawn or unfinished at the
//! last turn, and the mean number of turns a game lasted. The decks take turns to go first:
//! in game `i` of `n` decks, seat `s` holds deck `(s + i) mod n`, so each deck goes first
//! in every `n`th game and sits at each place at the table as often. With two decks, the
//! list's deck goes first in the even-numbered games. Lists of a game with commanders that
//! each name theirs, such as Magic's, play a Commander game, dealt by the game's own rules:
//! in Magic each commander starts in the command zone, and each player at 40 life. No
//! number of a matchup has a closed form, and none is checked.

use std::sync::Arc;

use riffle_engine::language::Behaviour;
use riffle_engine::policy::{self, Params, Policy, Seated};
use riffle_engine::rng::Stream;
use riffle_engine::{Chooser, Game, Played, PlayerId, Problem, Seats};
use serde_json::json;

use crate::definition::{Matchup, Player};
use crate::results::Row;
use crate::statistics::bootstrap_mean;
use crate::tally::count;

pub(crate) struct Plan<'a> {
    played: Played,
    matchup: &'a Matchup,
    /// The list's deck, then each opponent's.
    decks: Vec<Vec<Arc<Behaviour>>>,
    /// Each deck's sideboard, in the same order.
    sideboards: Vec<Vec<Arc<Behaviour>>>,
    /// Each deck's commanders, in a Commander game.
    commanders: Option<Vec<Vec<Arc<Behaviour>>>>,
}

impl<'a> Plan<'a> {
    pub fn new(
        played: Played,
        matchup: &'a Matchup,
        [decks, sideboards]: [Vec<Vec<Arc<Behaviour>>>; 2],
        commanders: Option<Vec<Vec<Arc<Behaviour>>>>,
    ) -> Result<Self, Problem> {
        for player in &matchup.policies {
            seat(&played, player, 0, 0, 1)?;
        }
        Ok(Self {
            played,
            matchup,
            decks,
            sideboards,
            commanders,
        })
    }

    /// Play the games and return the counters: the games each deck won, the games drawn or
    /// unfinished, then the games by the turns they lasted.
    pub fn tally(&self, seed: u64, games: u64, threads: usize) -> Vec<u64> {
        let (turns, decks) = (self.matchup.turns, self.decks.len());
        let drawn = decks;
        let lasted = drawn + 1;
        let player = || {
            move |index: u64, counters: &mut [u64]| {
                let deck = |seat: usize| deck_at(seat, index, decks);
                let policy_seed = Stream::seating(seed, index).word64();
                let mut choosers: Vec<Box<dyn Policy>> = (0..decks)
                    .map(|at| {
                        let named = &self.matchup.policies[deck(at)];
                        seat(&self.played, named, policy_seed, at, turns)
                            .expect("the policies were checked")
                    })
                    .collect();
                let chosen = choosers.iter_mut();
                let mut seats = Seats(
                    chosen
                        .map(|policy| policy.as_mut() as &mut dyn Chooser)
                        .collect(),
                );
                let mut game = self.deal(deck, Stream::game(seed, index));
                (self.played.rules.start)(&mut game, &mut seats);
                (self.played.rules.play)(&mut game, &mut seats, turns);
                match game.winner() {
                    Some(winner) => counters[deck(winner)] += 1,
                    None => counters[drawn] += 1,
                }
                counters[lasted + game.turns_played.min(turns) as usize] += 1;
            }
        };
        count(games, threads, lasted + turns as usize + 1, player)
    }

    /// A game not yet started, with the deck given for each seat and its sideboard.
    fn deal(&self, deck: impl Fn(usize) -> usize, stream: Stream) -> Game {
        let seated = |seat| self.decks[deck(seat)].clone();
        let mut game = match (&self.commanders, self.played.commander()) {
            (Some(commanders), Some(rules)) => {
                let commanded = |seat| (commanders[deck(seat)].clone(), seated(seat));
                let decks: Vec<_> = (0..self.decks.len()).map(commanded).collect();
                (rules.deal)(&decks, stream)
            }
            _ => {
                let decks: Vec<_> = (0..self.decks.len()).map(seated).collect();
                (self.played.rules.deal)(&decks, stream)
            }
        };
        for seat in 0..self.decks.len() {
            game.deal_sideboard(seat, &self.sideboards[deck(seat)]);
        }
        game
    }

    /// The estimates the counters give.
    pub fn rows(&self, counters: &[u64], games: u64, seed: u64, threads: usize) -> Vec<Row> {
        let decks = self.decks.len();
        let lasted = bootstrap_mean(&counters[decks + 1..], seed, 0, threads);
        let won = (0..decks)
            .map(|deck| Row::share("won", &about(Some(deck), decks), counters[deck], games));
        let mut rows: Vec<Row> = won.collect();
        rows.push(Row::share(
            "drawn",
            &about(None, decks),
            counters[decks],
            games,
        ));
        rows.push(Row::new("mean_turns", &about(None, decks), lasted));
        rows
    }
}

/// The deck at a seat in a numbered game of a matchup of `decks`: seat `s` of game `i` holds
/// deck `(s + i) mod decks`, so the decks take turns to go first.
fn deck_at(seat: usize, game: u64, decks: usize) -> usize {
    let first = usize::try_from(game % decks as u64).expect("a deck's number is below the decks");
    (seat + first) % decks
}

/// What a row of a matchup of `decks` is about: the list's deck, an opponent's deck
/// numbered from 1 in the definition's order when there are several, or every deck.
fn about(deck: Option<usize>, decks: usize) -> String {
    match deck {
        Some(0) => "list".to_owned(),
        Some(_) if decks == 2 => "opponent".to_owned(),
        Some(deck) => format!("opponent {deck}"),
        None if decks == 2 => "either".to_owned(),
        None => "any".to_owned(),
    }
}

/// The policy a seat is played by, as the definition names it.
fn seat(
    played: &Played,
    player: &Player,
    seed: u64,
    seat: PlayerId,
    turns: u32,
) -> Result<Box<dyn Policy>, Problem> {
    let playouts = player
        .playouts
        .map(|playouts| ("playouts".to_owned(), json!(playouts)));
    let keep = (player.keep.as_ref()).map(|keep| ("keep".to_owned(), json!(keep)));
    let params: Params = playouts.into_iter().chain(keep).collect();
    let seated = Seated { seed, seat, turns };
    let pilots = played.pilots;
    policy::build(&player.name, Some(&player.version), &params, seated, pilots).ok_or_else(|| {
        let params = [
            ("name", json!(player.name)),
            ("version", json!(player.version)),
            ("policies", policy::listed(pilots)),
        ];
        Problem::new("run.policy_unknown", &params)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(
        played: &Played,
        name: &str,
        playouts: Option<u32>,
    ) -> Result<(&'static str, &'static str), Problem> {
        let player = Player {
            name: name.to_owned(),
            version: (if name == "curve" { "2" } else { "1" }).to_owned(),
            playouts,
            keep: None,
        };
        seat(played, &player, 0, 1, 10).map(|policy| policy.named())
    }

    #[test]
    fn a_seat_is_played_by_an_engine_policy_or_its_games_pilot() {
        let (magic, fab) = (&riffle_engine_mtg::PLAYED, &riffle_engine_fab::PLAYED);
        assert_eq!(named(magic, "search", Some(4)), Ok(("search", "1")));
        assert_eq!(named(fab, "ismcts", Some(4)), Ok(("ismcts", "1")));
        assert_eq!(named(magic, "curve", None), Ok(("curve", "2")));
        assert_eq!(named(fab, "strike", None), Ok(("strike", "1")));
        let keeping = Player {
            name: "curve".to_owned(),
            version: "2".to_owned(),
            playouts: None,
            keep: Some(vec![(2, 5), (1, 5)]),
        };
        let keeping = seat(magic, &keeping, 0, 1, 10).map(|policy| policy.named());
        assert_eq!(
            keeping,
            Ok(("curve", "2")),
            "a pilot keeps hands by its table"
        );

        let refused = named(magic, "strike", None).unwrap_err();
        assert_eq!(refused.code, "run.policy_unknown");
        let offered = refused.params["policies"].as_array().unwrap();
        let names: Vec<_> = offered.iter().map(|known| known["name"].as_str()).collect();
        assert_eq!(
            names,
            [
                Some("random"),
                Some("search"),
                Some("ismcts"),
                Some("curve")
            ]
        );
        assert!(
            named(magic, "search", None).is_err(),
            "a search needs its playouts"
        );
        assert!(
            named(magic, "random", Some(4)).is_err(),
            "random takes no playouts"
        );
    }

    #[test]
    fn the_decks_take_turns_at_every_seat_and_each_row_names_its_deck() {
        let seats = |game, decks| {
            (0..decks)
                .map(|seat| deck_at(seat, game, decks))
                .collect::<Vec<_>>()
        };
        assert_eq!(seats(0, 2), [0, 1]);
        assert_eq!(
            seats(1, 2),
            [1, 0],
            "two decks change seats every other game"
        );
        assert_eq!(seats(1, 4), [1, 2, 3, 0]);
        assert_eq!(seats(6, 4), [2, 3, 0, 1]);
        let named: Vec<String> = (0..4).map(|deck| about(Some(deck), 4)).collect();
        assert_eq!(named, ["list", "opponent 1", "opponent 2", "opponent 3"]);
        assert_eq!(
            (about(Some(1), 2), about(None, 2)),
            ("opponent".to_owned(), "either".to_owned())
        );
        assert_eq!(about(None, 3), "any");
    }

    #[test]
    fn decks_with_commanders_or_partners_are_dealt_a_commander_game() {
        let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../contracts/examples/commander.json");
        let (experiment, inputs) = crate::files::read(&example).expect("the example reads");
        let crate::definition::Kind::Matchup(matchup) = &experiment.run else {
            panic!("the example is a matchup")
        };
        let library = (inputs.behaviours.unwrap())
            .library(riffle_engine_mtg::GAME)
            .unwrap();
        let deck = library.deck([("mountain", 99)]);
        let led_by = |names: &[&str]| -> Vec<_> {
            (names.iter())
                .flat_map(|name| library.deck([(*name, 1)]))
                .collect()
        };
        let commanders = [
            &["legion-warlord"][..],
            &["sakashima-of-a-thousand-faces", "rograkh-son-of-rohgahh"],
            &["tester-commander"],
            &["kaervek-the-merciless"],
        ]
        .map(led_by)
        .to_vec();
        let plan = Plan::new(
            riffle_engine_mtg::PLAYED,
            matchup,
            [vec![deck; 4], vec![Vec::new(); 4]],
            Some(commanders),
        )
        .unwrap();
        let game = plan.deal(|seat| deck_at(seat, 1, 4), Stream::game(1, 1));
        assert_eq!(game.players().len(), 4);
        assert!(game.players().iter().all(|player| player.life == 40));
        let commanding: Vec<Vec<String>> = (0..4)
            .map(|seat| {
                let command = game.in_zone(riffle_engine::Zone::COMMAND);
                let owned = command
                    .filter_map(|id| game.object(id))
                    .filter(|object| object.owner == seat);
                owned.map(|object| object.printed.name.clone()).collect()
            })
            .collect();
        assert_eq!(
            commanding,
            [
                &["Sakashima of a Thousand Faces", "Rograkh, Son of Rohgahh"][..],
                &["Tester Commander"],
                &["Kaervek the Merciless"],
                &["Legion Warlord"],
            ],
            "each seat's commanders are its deck's"
        );
    }
}
