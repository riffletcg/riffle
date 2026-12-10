//! A game played one decision at a time over plain data, as a playtest and a learner play
//! it, and the search that plays a seat.

use riffle_engine::environment::{self, Entry, Observation, Plays, Seat, State, Table};
use riffle_engine::policy::{Search, Uniform};
use riffle_engine::rng::{Stream, Use};
use riffle_engine::{Asked, Chooser, Decision, Game, Problem, Seats, Zone};
use riffle_engine_mtg::{GAME, PLAYED, RULES, new_game, play, start};
use riffle_engine_testing::release;
use serde_json::{Value, json};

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

/// A seat with the red-green deck, played as the table's JSON says, such as
/// `{"policy": "search", "playouts": 8}`.
fn seat(plays: Value) -> Seat {
    let deck = RED_GREEN.iter().map(|(item, count)| Entry {
        item_id: (*item).to_owned(),
        count: *count,
    });
    Seat {
        deck: deck.collect(),
        sideboard: Vec::new(),
        plays: serde_json::from_value::<Plays>(plays).expect("the seat reads"),
    }
}

fn person() -> Seat {
    seat(json!({"policy": "person"}))
}

fn random() -> Seat {
    seat(json!({"policy": "random"}))
}

fn reset(seed: u64, table: Table) -> Result<Observation, Problem> {
    environment::reset(PLAYED, seed, table)
}

fn step(state: State, action: usize) -> Result<Observation, Problem> {
    environment::step(PLAYED, state, action)
}

fn table(seats: Vec<Seat>, turns: u32, goldfish: bool) -> Table {
    let library = release(GAME);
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

#[test]
fn a_seats_sideboard_is_dealt_outside_the_game_and_seen_only_by_that_seat() {
    let lessons = Entry {
        item_id: "lesson-card".to_owned(),
        count: 2,
    };
    let learner = Seat {
        sideboard: vec![lessons],
        ..person()
    };
    let mut dealt = table(vec![learner, random()], 4, false);
    dealt
        .behaviours
        .extend(release(GAME).get("lesson-card").cloned());
    let observed = reset(3, dealt).expect("the table deals");
    let seen = &observed.view;
    assert_eq!(seen.seat, 0, "the person is asked");
    assert_eq!(
        (
            seen.players[0].count(Zone::SIDEBOARD),
            seen.players[1].count(Zone::SIDEBOARD)
        ),
        (2, 0)
    );
    assert!(seen.players[1].cards(Zone::SIDEBOARD).is_none());
    let cards = seen.players[0]
        .cards(Zone::SIDEBOARD)
        .map_or(&[][..], Vec::as_slice);
    let names: Vec<&str> = cards.iter().map(|card| card.name.as_str()).collect();
    assert_eq!(names, ["Lesson Card", "Lesson Card"]);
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
    let goldfish = table(vec![person()], 6, true);
    let first = reset(7, goldfish.clone()).expect("the table deals");
    let asked = first.asking.as_ref().expect("the person is asked first");
    assert_eq!(
        asked.asked,
        Asked::Mulligan,
        "the first question is the opening hand"
    );
    assert_eq!(first.view.players[0].count(Zone::HAND), 7);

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
    let first = reset(7, table(vec![person()], 3, true)).unwrap();
    let wrong = step(first.state.clone(), 99).expect_err("there is no 100th option");
    assert_eq!(wrong.code, "engine.action_invalid");

    let ended = to_the_end(first, |_| 0);
    let late = step(ended.state, 0).expect_err("a finished game takes no answer");
    assert_eq!(late.code, "engine.game_over");

    let mut unknown = table(vec![person()], 3, true);
    unknown
        .behaviours
        .retain(|document| document.item_id != "forest");
    let missing = reset(7, unknown).expect_err("a card with no behaviour cannot be dealt");
    assert_eq!(missing.code, "engine.no_behaviour");
    assert_eq!(missing.params["item_id"], "forest");

    let crowded = table(vec![person(), random()], 3, true);
    assert_eq!(reset(7, crowded).unwrap_err().code, "engine.setup_invalid");
}

#[test]
fn against_a_policy_only_the_person_is_asked_and_sees_only_their_own_hand() {
    let seats = vec![person(), random()];
    let mut observed = reset(11, table(seats, 8, false)).unwrap();
    let mut asked = 0;
    while !observed.over {
        let asking = observed.asking.as_ref().unwrap();
        assert_eq!(asking.seat, 0);
        assert!(
            observed.view.players[0].cards(Zone::HAND).is_some()
                && observed.view.players[1].cards(Zone::HAND).is_none()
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
    let library = release(GAME);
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
    let seats = vec![seat(json!({"policy": "search", "playouts": 8})), random()];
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

#[test]
fn a_person_in_the_second_seat_never_sees_the_first_seats_hand_even_at_the_end() {
    // As a page plays: the table and every state go over the wire as JSON.
    let wire = |state: &State| serde_json::from_str(&serde_json::to_string(state).unwrap());
    let table: Table = serde_json::from_value(json!(table(vec![random(), person()], 8, false)))
        .expect("the table reads");
    let mut observed = reset(13, table).unwrap();
    let mut shown = vec![];
    loop {
        shown.push(observed.view.clone());
        if observed.over {
            break;
        }
        assert_eq!(observed.asking.as_ref().unwrap().seat, 1);
        observed = step(wire(&observed.state).unwrap(), 0).unwrap();
    }
    assert!(shown.len() > 2, "the person was asked more than once");
    for view in &shown {
        assert_eq!(view.seat, 1, "every view is the person's");
        assert!(
            view.players[0].cards(Zone::HAND).is_none()
                && view.players[1].cards(Zone::HAND).is_some()
        );
    }
}

#[test]
fn the_goldfish_pilot_sits_at_a_table_and_a_policy_the_game_lacks_is_refused() {
    let seats = vec![seat(json!({"policy": "curve", "keep": [[2, 5]]})), random()];
    let observed = reset(5, table(seats, 6, false)).unwrap();
    assert!(
        observed.over,
        "no person sits, so the game plays to its end"
    );
    assert_eq!(observed.policies[0], ("curve".to_owned(), "2".to_owned()));
    assert!(observed.log.iter().any(|logged| logged.seat == 0));

    let refused = |plays: Value| reset(5, table(vec![seat(plays), random()], 6, false));
    let wrong = [
        json!({"policy": "greedy"}),
        json!({"policy": "search"}),
        json!({"policy": "search", "playouts": 0}),
        json!({"policy": "random", "playouts": 8}),
        json!({"policy": "random", "version": "2"}),
        json!({"policy": "person", "playouts": 8}),
    ];
    for plays in wrong {
        let problem = refused(plays.clone()).expect_err("the seat cannot be played");
        assert_eq!(problem.code, "engine.setup_invalid", "{plays}");
    }
    let strike = refused(json!({"policy": "strike"})).unwrap_err();
    assert_eq!(
        strike.params["policy"], "strike",
        "Magic has no Flesh and Blood pilot"
    );

    // Played by the engine's policies alone, a game has no pilot.
    let curve = vec![seat(json!({"policy": "curve"})), random()];
    let alone = environment::reset(&RULES, 5, table(curve, 6, false)).unwrap_err();
    assert_eq!(alone.code, "engine.setup_invalid");
}

#[test]
fn a_deck_larger_than_any_format_allows_is_refused_before_it_is_dealt() {
    let mut huge = table(vec![person()], 3, true);
    huge.seats[0].deck[0].count = u32::MAX;
    let refused = reset(7, huge).expect_err("no format has four billion cards");
    assert_eq!(refused.code, "engine.setup_invalid");
    assert_eq!(refused.params["most"], 500);

    // 501 cards over two entries is one card too many.
    let mut over = table(vec![person(), random()], 3, false);
    over.seats[1].deck.truncate(2);
    (over.seats[1].deck[0].count, over.seats[1].deck[1].count) = (400, 101);
    let refused = reset(7, over).expect_err("a seat holds at most 500 cards");
    assert_eq!(
        (
            refused.params["seat"].as_u64(),
            refused.params["cards"].as_u64()
        ),
        (Some(1), Some(501))
    );
}
