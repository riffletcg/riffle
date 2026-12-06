//! A game played one decision at a time over plain data, as a playtest and a learner play
//! it, and the search that plays a seat.

use std::path::PathBuf;

use riffle_engine::Asked;
use riffle_engine::rng::{Stream, Use};
use riffle_engine::{Chooser, Decision, Game, Seats};
use riffle_engine_mtg::environment::{Entry, Observation, Plays, Seat, State, Table, reset, step};
use riffle_engine_mtg::policy::{Search, Uniform};
use riffle_engine_mtg::{Library, new_game, play, start};

const RED_GREEN: [(&str, u32); 11] = [
    ("mountain", 12),
    ("forest", 12),
    ("raging-goblin", 4),
    ("llanowar-elves", 4),
    ("lightning-bolt", 4),
    ("giant-growth", 4),
    ("grizzly-bears", 4),
    ("sudden-shock", 4),
    ("guttersnipe", 4),
    ("prodigal-pyromancer", 4),
    ("dungrove-elder", 4),
];

fn library() -> Library {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../behaviours/mtg");
    Library::read(&folder).expect("the behaviours release reads")
}

fn seat(plays: Plays) -> Seat {
    let deck = RED_GREEN.iter().map(|(item, count)| Entry {
        item_id: (*item).to_owned(),
        count: *count,
    });
    Seat {
        deck: deck.collect(),
        plays,
    }
}

fn table(seats: Vec<Seat>, turns: u32, goldfish: bool) -> Table {
    let library = library();
    let used = RED_GREEN
        .iter()
        .filter_map(|(item, _)| library.get(item).cloned());
    Table {
        game: None,
        seats,
        behaviours: used.collect(),
        turns,
        goldfish,
    }
}

/// Play a game to its end, the person always taking the option at `pick` of those offered.
fn to_the_end(mut observed: Observation, pick: impl Fn(&Observation) -> usize) -> Observation {
    while !observed.over {
        let action = pick(&observed);
        observed = step(observed.state, action).expect("an offered option is taken");
    }
    observed
}

#[test]
fn a_goldfish_game_is_played_one_decision_at_a_time_and_replays_from_its_log() {
    let goldfish = table(vec![seat(Plays::Person)], 6, true);
    let first = reset(7, goldfish.clone()).expect("the table deals");
    let asked = first.asking.as_ref().expect("the person is asked first");
    assert_eq!(
        asked.asked,
        Asked::Mulligan,
        "the first question is the opening hand"
    );
    assert_eq!(first.view.players[0].hand, 7);

    // The hand is kept, and at every other decision the last option is taken: casting
    // rather than passing, where there is a choice.
    let last = |observed: &Observation| match observed.asking.as_ref().unwrap() {
        asking if asking.asked == Asked::Mulligan => 0,
        asking => asking.options.len() - 1,
    };
    let ended = to_the_end(first, last);
    assert!(
        ended.over && ended.turn <= 6,
        "the game ends by its sixth turn"
    );
    assert!(
        ended.log.iter().all(|logged| logged.seat == 0),
        "only the pilot is asked"
    );

    // The state is plain data: written out and read back, its log replays the same game.
    let written = serde_json::to_string(&ended.state).unwrap();
    let read: State = serde_json::from_str(&written).unwrap();
    let mut again = reset(7, goldfish).unwrap();
    for action in &read.log {
        again = step(again.state, *action).unwrap();
    }
    assert_eq!(
        again, ended,
        "the same answers from the same seed give the same game"
    );
}

#[test]
fn a_wrong_answer_is_refused_with_a_code() {
    let first = reset(7, table(vec![seat(Plays::Person)], 3, true)).unwrap();
    let wrong = step(first.state.clone(), 99).expect_err("there is no 100th option");
    assert_eq!(wrong.code, "engine.action_invalid");

    let ended = to_the_end(first, |_| 0);
    let late = step(ended.state, 0).expect_err("a finished game takes no answer");
    assert_eq!(late.code, "engine.game_over");

    let mut unknown = table(vec![seat(Plays::Person)], 3, true);
    unknown
        .behaviours
        .retain(|document| document.item_id != "forest");
    let missing = reset(7, unknown).expect_err("a card with no behaviour cannot be dealt");
    assert_eq!(missing.code, "engine.no_behaviour");
    assert_eq!(missing.params["item_id"], "forest");

    let crowded = table(vec![seat(Plays::Person), seat(Plays::Random)], 3, true);
    assert_eq!(reset(7, crowded).unwrap_err().code, "engine.setup_invalid");
}

#[test]
fn against_a_policy_only_the_person_is_asked_and_sees_only_their_own_hand() {
    let seats = vec![seat(Plays::Person), seat(Plays::Random)];
    let mut observed = reset(11, table(seats, 8, false)).unwrap();
    let mut asked = 0;
    while !observed.over {
        let asking = observed.asking.as_ref().unwrap();
        assert_eq!(asking.seat, 0);
        assert!(
            observed.view.players[0].cards.is_some() && observed.view.players[1].cards.is_none()
        );
        asked += 1;
        observed = step(observed.state, 0).unwrap();
    }
    assert!(
        observed.log.iter().any(|logged| logged.seat == 1),
        "the policy played"
    );
    assert!(asked > 10, "the person was asked {asked} times");
    println!(
        "A person was asked {asked} times in a game against a random seat, and saw only their own hand."
    );
}

/// Two seats, each a policy, played straight through.
fn duel(seed: u64, mut first: impl Chooser, mut second: impl Chooser, turns: u32) -> Game {
    let library = library();
    let deck = library.deck(RED_GREEN.iter().map(|(item, count)| (*item, *count)));
    let mut game = new_game(&[deck.clone(), deck], Stream::new(seed, Use::Games, 0));
    let mut seats = Seats(vec![&mut first, &mut second]);
    start(&mut game, &mut seats);
    play(&mut game, &mut seats, turns);
    game
}

#[test]
fn a_search_replays_identically_and_reads_nothing_hidden() {
    // Asks the search at every decision twice: on the game, and on a copy with every card
    // its seat cannot see dealt again. A search that read a hidden card could differ.
    struct Checked {
        search: Search,
        redealt: Stream,
    }
    impl Chooser for Checked {
        fn choose(&mut self, game: &Game, decision: &Decision) -> usize {
            let other = game.sample(decision.player, &mut self.redealt);
            let mut twin = self.search.clone();
            let place = self.search.choose(game, decision);
            assert_eq!(
                place,
                twin.choose(&other, decision),
                "the hidden cards changed the choice"
            );
            place
        }
    }
    let checked = Checked {
        search: Search::new(3, 0, 16, 12),
        redealt: Stream::new(3, Use::Replicates, 0),
    };
    let game = duel(3, checked, Uniform::new(3, 1), 12);
    let again = duel(3, Search::new(3, 0, 16, 12), Uniform::new(3, 1), 12);
    assert_eq!(
        game.history, again.history,
        "the same seed gives the same game"
    );
    println!("A search chose alike with the hidden cards dealt again, and replayed the same game.");
}

#[test]
fn a_search_plays_a_seat_of_the_environment_as_it_plays_straight_through() {
    let seats = vec![seat(Plays::Search { playouts: 8 }), seat(Plays::Random)];
    let observed = reset(5, table(seats, 8, false)).unwrap();
    assert!(
        observed.over && observed.asking.is_none(),
        "no person sits, so no one is asked"
    );
    let straight = duel(5, Search::new(5, 0, 8, 8), Uniform::new(5, 1), 8);
    assert_eq!(observed.winner, straight.winner());
    assert_eq!(observed.turn, straight.turn);
    assert_eq!(observed.policies[0], ("search".to_owned(), "1".to_owned()));
}
