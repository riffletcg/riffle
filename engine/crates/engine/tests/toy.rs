//! A toy game played from `Rules` alone, as a new game's crate would write it: each player
//! starts at 10 life with a deck of Sparks, an instant that costs one ember and deals 1
//! damage to a player. A turn is a draw, an ember in the pool, and a main step; then the
//! turn's spent Sparks go from the discard pile to the ashes, and the pool empties. A
//! player with no life left loses, and drawing from an empty deck does nothing.
//!
//! The toy declares what is its own as data, as a new game does: its ember, which is red
//! mana in the cost notation, and its ashes, a zone each player has. It keeps one thing of
//! its own in its extension, the turns each player has taken.

use std::sync::Arc;

use riffle_engine::goldfish::{self, Outcome, PILOT, Setup, best, first_turn, target_score};
use riffle_engine::language::{Behaviour, Zone};
use riffle_engine::mana::{Mana, Resources, kind};
use riffle_engine::rng::Stream;
use riffle_engine::{
    Choice, Chooser, Decision, Extension, Game, Interactions, Played, PlayerId, Random, Rules,
    Seats, Target, What, Zones, zone,
};

const LIFE: i32 = 10;
const DRAWN: usize = 3;
/// The toy's one kind of mana, an ember, by its letter in the cost notation.
const EMBER: char = 'R';

/// Where a turn's spent Sparks go when it ends.
fn ashes() -> Zone {
    zone!("ashes")
}

/// The toy's own state in a game: the turns each player has taken.
#[derive(Clone, Debug)]
struct Toy {
    turns: Vec<u32>,
}

impl Extension for Toy {}

static RULES: Rules = Rules {
    game: "toy",
    deal,
    goldfish: |deck, stream| deal(&[deck.to_vec(), Vec::new()], stream),
    start,
    play,
    play_out: |game, setup, pilot| {
        goldfish::play_out(game, setup, pilot, |game, seats, _| turn(game, seats))
    },
    state_based_actions,
    intrinsic: |_| Vec::new(),
    keywords: |_, _| {},
    main_phase: |game| game.step == "main",
    timely: |game, player, _| game.own_time(player),
    actions: |_, _| 0,
    allows: |_, _| true,
    damage,
    defending: |_, _| None,
    enters: |_, _| {},
    permanent: |_| false,
    resolve: |game, chooser| {
        game.resolve_top(chooser);
        true
    },
    resumable: |_, _| false,
    resume: |_, _, _| {},
    face_down: |_| Arc::default(),
    designation: |_| None,
    zones: Zones::new(
        &[
            ("library", "deck"),
            ("hand", "hand"),
            ("graveyard", "discard"),
            ("stack", "stack"),
            ("ashes", "ashes"),
        ],
        &["hand"],
        &[],
    ),
    resources: Resources {
        kinds: &[EMBER],
        given_up: None,
    },
    interactions: Interactions {
        replacements_by_kind: false,
        removals_first: false,
    },
    extension: |players| {
        Arc::new(Toy {
            turns: vec![0; players],
        })
    },
};

fn deal(decks: &[Vec<Arc<Behaviour>>], stream: Stream) -> Game {
    let mut game = Game::new(&RULES, decks.len(), LIFE, stream);
    for (player, deck) in decks.iter().enumerate() {
        for card in deck.iter().rev() {
            game.add_card(player, Arc::clone(card), Zone::LIBRARY);
        }
    }
    game
}

fn start(game: &mut Game, chooser: &mut dyn Chooser) {
    for player in 0..game.players().len() {
        game.shuffle_library(player);
        for _v in 0..DRAWN {
            game.draw(player, chooser);
        }
    }
}

fn turn(game: &mut Game, chooser: &mut dyn Chooser) {
    let active = game.active;
    game.set_turn(active, game.turn + 1);
    game.extension_mut::<Toy>().turns[active] += 1;
    game.draw(active, chooser);
    let ember = Mana::one(kind(EMBER).expect("an ember is a kind of mana"));
    game.pool_mut(active).add(&ember, false);
    if game.begin("main", chooser) {
        game.run_priority(chooser);
    }
    let spent = game.player(active).graveyard.clone();
    for card in spent {
        game.move_to(card, ashes(), chooser);
    }
    game.empty_mana();
}

fn play(game: &mut Game, chooser: &mut dyn Chooser, turns: u32) {
    while !game.over() && game.turn < turns {
        turn(game, chooser);
        let next = game.next_player(game.active);
        game.set_turn(next, game.turn);
    }
}

fn state_based_actions(game: &mut Game, chooser: &mut dyn Chooser) -> bool {
    let losing: Vec<PlayerId> = (0..game.players().len())
        .filter(|seat| {
            let player = game.player(*seat);
            !player.lost && player.life <= 0
        })
        .collect();
    game.lose(&losing, chooser);
    !losing.is_empty()
}

fn damage(
    game: &mut Game,
    _: &mut dyn Chooser,
    _: riffle_engine::ObjectId,
    to: Target,
    amount: u32,
    _: bool,
    _: bool,
) {
    if let Target::Player(player) = to {
        game.lose_life(player, amount);
        game.note(player, What::Damaged(amount));
    }
}

fn sparks(count: usize) -> Vec<Arc<Behaviour>> {
    let spark: Behaviour = serde_json::from_value(serde_json::json!({
        "name": "Spark",
        "cost": "{R}",
        "types": ["instant"],
        "abilities": [{
            "kind": "spell",
            "targets": [{"players": true}],
            "effects": [{"damage": {"amount": 1, "to": {"target": 0}}}]
        }]
    }))
    .expect("a Spark reads");
    // Every Spark shares the one behaviour, as a deck's copies of a card do.
    let spark = Arc::new(spark);
    (0..count).map(|_v| Arc::clone(&spark)).collect()
}

/// Cast whenever it can, at an opponent.
struct Eager;

impl Chooser for Eager {
    fn choose(&mut self, game: &Game, decision: &Decision) -> usize {
        let score = |option: &Choice| match option {
            Choice::Pass => Some(0),
            Choice::Target(_) => target_score(game, decision.player, option),
            _ => Some(1),
        };
        best(&decision.options, score).unwrap_or(0)
    }
}

/// Two players at random, to the end.
fn duel(seed: u64) -> Game {
    let mut game = (RULES.deal)(&[sparks(20), sparks(20)], Stream::game(seed, 0));
    let (mut first, mut second) = (
        Random(Stream::seating(seed, 0)),
        Random(Stream::seating(seed, 1)),
    );
    let mut seats = Seats(vec![&mut first, &mut second]);
    (RULES.start)(&mut game, &mut seats);
    (RULES.play)(&mut game, &mut seats, 100);
    game
}

#[test]
fn a_game_given_only_its_rules_is_played_to_its_end_the_same_way_from_the_same_seed() {
    for seed in 0..8 {
        let game = duel(seed);
        assert!(game.over(), "seed {seed}: the game ended");
        assert_eq!(
            game.check(),
            Ok(()),
            "seed {seed}: the state is one the rules allow"
        );
        let winner = game.winner().expect("someone won");
        assert!(
            game.player(1 - winner).life <= 0,
            "seed {seed}: the loser has no life"
        );
        let turns = &game.extension::<Toy>().turns;
        assert_eq!(
            turns.iter().sum::<u32>(),
            game.turn,
            "the toy counted every turn"
        );
        // Each Spark cast dealt 1 damage, and went to its owner's ashes as their turn ended
        // or is in the discard pile of the turn the game ended in.
        let players = game.players().iter();
        let dealt: i32 = players.clone().map(|player| LIFE - player.life).sum();
        let spent: usize = players
            .map(|player| player.cards(ashes()).len() + player.graveyard.len())
            .sum();
        assert_eq!(
            usize::try_from(dealt).unwrap(),
            spent,
            "seed {seed}: every spent Spark is in the ashes or the last turn's discard"
        );
        let again = duel(seed);
        assert_eq!((again.winner(), again.turn), (game.winner(), game.turn));
    }
    println!("✓ Eight toy games played to a winner, each the same when played again.");
}

#[test]
fn a_toy_goldfish_pilot_deals_its_damage_as_soon_as_it_can() {
    let mut pilot = Eager;
    let setup = Setup {
        turns: 4,
        on_the_play: true,
    };
    let game = goldfish::goldfish(
        &RULES,
        &sparks(20),
        &[],
        Stream::game(1, 0),
        setup,
        &mut pilot,
    );
    // The pilot holds more Sparks than it can pay for: each turn's one ember casts one.
    assert_eq!(game.player(1).life, LIFE - 4);
    assert_eq!(first_turn(&game, &Outcome::Damage(3)), Some(3));
    assert_eq!(game.extension::<Toy>().turns[PILOT], 4);
    let pilot = game.player(PILOT);
    assert_eq!((pilot.cards(ashes()).len(), pilot.graveyard.len()), (4, 0));
    assert_eq!(pilot.mana.total(), 0, "the pool empties as each turn ends");
    println!("✓ The toy pilot casts a Spark with each turn's ember, and its ashes hold all four.");
}

#[test]
fn a_game_played_from_its_rules_alone_reads_a_main_deck_and_a_sideboard() {
    let played = Played::of(&RULES);
    assert_eq!(played.game(), "toy");
    let sections: Vec<&str> = played.sections.iter().map(|section| section.name).collect();
    assert_eq!(sections, ["sideboard"]);
    assert!(!played.watches(&Outcome::Lands(1)));
    assert!(played.watches(&Outcome::Damage(1)));
    println!("✓ The toy, described by its rules alone, reads a main deck and a sideboard.");
}

#[test]
fn the_toy_declares_its_zones_and_its_mana_and_refuses_a_behaviour_naming_another_zone() {
    assert_eq!(RULES.zones.called(Zone::LIBRARY), "deck");
    assert_eq!(RULES.zones.declared(), [ashes()]);
    assert_eq!(RULES.zones.named("ashes"), Some(ashes()));
    assert!(!RULES.zones.has(Zone::BATTLEFIELD));
    let red = kind(EMBER).unwrap();
    assert_eq!(RULES.resources.colours().collect::<Vec<_>>(), [red]);
    assert_eq!(RULES.lacks(&sparks(1)[0]), None);
    let returning: Behaviour = serde_json::from_value(serde_json::json!({
        "name": "Rekindle",
        "cost": "{R}",
        "types": ["instant"],
        "abilities": [{
            "kind": "spell",
            "targets": [{"objects": {"zone": "ashes"}}],
            "effects": [{"return": {"what": {"target": 0}, "to": "battlefield"}}]
        }]
    }))
    .expect("a behaviour may name any zone");
    assert_eq!(RULES.lacks(&returning), Some(Zone::BATTLEFIELD));
    println!(
        "✓ The toy declares its ashes and its ember, and refuses a behaviour that names the battlefield."
    );
}
