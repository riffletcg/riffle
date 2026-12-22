//! Flesh and Blood's scenarios: how a scenario sets up a game, what each of its steps does,
//! and a deck checked against a format with the problems the rules say it has. Cards are
//! named by their item ids, since the cards of a pitch triplet share a name. What every
//! game's scenarios share is in `riffle_engine::scenario`.

use std::collections::BTreeMap;
use std::sync::Arc;

use riffle_engine::language::Behaviour;
use riffle_engine::library::Library;
use riffle_engine::mana::Mana;
use riffle_engine::rng::Stream;
use riffle_engine::scenario::{self, Answers, Expectations, Script, counted, is_target};
use riffle_engine::{Asked, Choice, Chooser, Decision, Game, Object, ObjectId, Zone};
use serde::Deserialize;

use crate::deck::{LEGENDS, Legend, format, problems};
use crate::rules::{controlled, life};
use crate::{Deck, PHASES, RULES, combat, end_phase, equipped, start, turn};
use riffle_engine::Word;

/// Flesh and Blood's part of its scenarios.
pub struct FleshAndBlood;

/// A scenario of Flesh and Blood.
pub type Scenario = scenario::Scenario<FleshAndBlood>;

impl Script for FleshAndBlood {
    type Setup = Setup;
    type Step = Step;

    fn set_up(setup: &Setup, library: &Library) -> Result<Game, String> {
        setup.game(&Cards(library))
    }

    fn take(step: &Step, game: &mut Game, library: &Library) -> Vec<String> {
        take(game, &Cards(library), step)
    }
}

/// The game as a scenario begins: whose turn it is, the phase or step of combat, and
/// each player's side.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    #[serde(default)]
    active: usize,
    /// The phase or step of combat the game is in; the action phase unless said.
    #[serde(default = "action")]
    step: String,
    players: Vec<Seat>,
}

fn action() -> String {
    "action".to_owned()
}

/// One player's side as the scenario begins. A deck is listed from its top card down.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Seat {
    hero: String,
    /// Weapons, equipment, and other permanents put in the arena, each weapon and
    /// equipment as long as a zone it can be equipped to is empty.
    arena: Vec<String>,
    hand: Vec<String>,
    deck: Vec<String>,
    arsenal: Vec<String>,
    graveyard: Vec<String>,
    pitch: Vec<String>,
    /// Macros in the arena under this player's control, as a format's rules would give
    /// them (1.5.1b).
    macros: Vec<String>,
    /// The hero's life, when it is not the hero's printed life.
    life: Option<i32>,
    /// The action points; one for the turn-player in the action phase unless said.
    actions: Option<u32>,
    /// The resource points.
    resources: u32,
}

/// One step of a scenario of Flesh and Blood.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// Play a card from hand or arsenal: a split-card as its second side when `back` says.
    Play {
        player: usize,
        card: String,
        #[serde(default)]
        back: bool,
        #[serde(default)]
        choose: Vec<Answer>,
    },
    /// Activate an ability of a permanent: its first that can be activated.
    Activate {
        player: usize,
        card: String,
        #[serde(default)]
        choose: Vec<Answer>,
    },
    /// Every player passes in a row: the top of the stack resolves, or with the stack
    /// empty the step of combat ends and the next begins.
    Pass {
        #[serde(default = "scenario::once")]
        times: u32,
        #[serde(default)]
        choose: Vec<Answer>,
    },
    /// The action phase ends, every player passing, and the end phase is played.
    EndTurn {
        #[serde(default)]
        choose: Vec<Answer>,
    },
    /// The start-of-game procedure.
    Start {
        #[serde(default)]
        choose: Vec<Answer>,
    },
    /// Whole turns are played in order from the active player's, every player passing.
    Turns {
        count: u32,
        #[serde(default)]
        choose: Vec<Answer>,
    },
    Expect(Box<Expect>),
    /// Check a deck against a format's deck rules, and expect exactly these problems.
    Deck(Box<DeckCheck>),
}

/// A deck checked against a format: the hero, the weapons and equipment, each card of the
/// deck with its copies, and the codes of the problems the deck has, in any order.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeckCheck {
    format: String,
    hero: String,
    #[serde(default)]
    arena: Vec<String>,
    cards: Vec<Copies>,
    #[serde(default)]
    problems: Vec<String>,
    /// The heroes' Living Legend points the deck is checked against, in place of those the
    /// crate was built with.
    #[serde(default)]
    legends: Option<Vec<Points>>,
}

/// A hero's Living Legend points, as `curation/living_legend/fab.toml` gives them.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Points {
    hero: String,
    #[serde(default)]
    young: bool,
    points: u32,
    #[serde(default)]
    weapons: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Copies {
    card: String,
    copies: usize,
}

/// An answer to a question the rules put, given in the order the questions come. A
/// question no answer is given for takes its first option.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Answer {
    Pitch(String),
    Defend(String),
    /// `player N` or a card.
    Target(String),
    Arsenal(String),
    Bottom(String),
    /// What an attack attacks: `player N`, or an ally.
    Attack(String),
    /// A card an effect has its player choose: to search for, to discard, or to choose.
    Choose(String),
    /// The player, `player N`, who applies their replacement effects first (6.5.2).
    First(String),
    /// The option `Yes`, wherever it is offered.
    Yes {},
    /// The option `No`, wherever it is offered.
    No {},
}

/// What must be true of the game. Only what is named is checked.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Expect {
    life: Option<Vec<i32>>,
    hand: Option<Vec<usize>>,
    deck: Option<Vec<usize>>,
    graveyard: Option<Vec<usize>>,
    pitch: Option<Vec<usize>>,
    arsenal: Option<Vec<usize>>,
    /// The objects in the arena each player controls, the hero among them.
    arena: Option<Vec<usize>>,
    actions: Option<Vec<u32>>,
    resources: Option<Vec<u32>>,
    /// Each card named is in the zone named: `deck`, `hand`, `arena`, `graveyard`,
    /// `banished`, `stack`, `pitch`, or `arsenal`.
    zones: Vec<Placed>,
    /// The attacks of the combat chain, in order.
    chain: Option<Vec<String>>,
    /// The cards defending the active chain link's attack.
    defending: Option<Vec<String>>,
    /// The cards on the stack, its top last.
    stack: Option<Vec<String>>,
    step: Option<String>,
    can: Vec<Action>,
    cannot: Vec<Action>,
    /// The top card of each player's deck, or nothing for an empty deck.
    top: Option<Vec<Option<String>>>,
    /// The players who have lost.
    lost: Option<Vec<usize>>,
    drawn: Option<bool>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Placed {
    card: String,
    zone: String,
    /// The counters it has there, when given.
    #[serde(default)]
    counters: Option<BTreeMap<Word, u32>>,
    /// Its life total there, when given: a living-card's base life less its damage.
    #[serde(default)]
    life: Option<u32>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Action {
    player: usize,
    #[serde(default)]
    play: Option<String>,
    /// Whether the card is played as a split-card's second side.
    #[serde(default)]
    back: bool,
    #[serde(default)]
    activate: Option<String>,
}

/// The cards a scenario names, by item id.
struct Cards<'a>(&'a Library);

impl Cards<'_> {
    /// The behaviour of an item.
    fn get(&self, item: &str) -> Result<Arc<Behaviour>, String> {
        let document = self.0.get(item).ok_or(format!("no behaviour for {item}"))?;
        Ok(Arc::clone(&document.behaviour))
    }

    /// The item an object is a card of; a token is the item with its name.
    fn item(&self, game: &Game, id: ObjectId) -> Option<String> {
        let object = game.object(id)?;
        let printed = &object.printed;
        let found = self.0.documents().find(|document| {
            Arc::ptr_eq(&document.behaviour, printed)
                || (object.token && document.behaviour.name == printed.name)
        });
        found.map(|document| document.item_id.clone())
    }

    fn is(&self, game: &Game, id: ObjectId, item: &str) -> bool {
        self.item(game, id).as_deref() == Some(item)
    }
}

/// Answers questions from a scenario's list, each when its question comes; a question no
/// answer is given for takes its first option.
struct Scripted<'a> {
    cards: &'a Cards<'a>,
    answers: Answers<Answer>,
}

impl Scripted<'_> {
    /// What went wrong: what stopped the step, and the answers no question asked for.
    fn finish(self, done: Result<(), String>) -> Vec<String> {
        let stopped = done.err().into_iter();
        stopped.chain(self.answers.problems()).collect()
    }
}

impl Chooser for Scripted<'_> {
    fn choose(&mut self, game: &Game, decision: &Decision) -> usize {
        let Some(answer) = self.answers.next() else {
            return 0;
        };
        let is = |id: ObjectId, item: &str| self.cards.is(game, id, item);
        let mut options = decision.options.iter();
        let place = match (answer, &decision.asked) {
            (Answer::Pitch(item), Asked::Pitch)
            | (Answer::Defend(item), Asked::Defend(_))
            | (Answer::Arsenal(item), Asked::Arsenal)
            | (Answer::Bottom(item), Asked::Bottom)
            | (Answer::Choose(item), Asked::Search | Asked::Choose | Asked::Discard) => {
                options.position(|option| matches!(option, Choice::Object(id) if is(*id, item)))
            }
            (Answer::Target(named), Asked::Target { .. })
            | (Answer::Attack(named), Asked::Attack(_))
            | (Answer::First(named), Asked::Replacement) => options.position(
                |option| matches!(option, Choice::Target(target) if is_target(target, named, is)),
            ),
            (Answer::Yes {}, _) => options.position(|option| *option == Choice::Yes),
            (Answer::No {}, _) => options.position(|option| *option == Choice::No),
            _ => None,
        };
        if place.is_some() {
            self.answers.take();
        }
        place.unwrap_or(0)
    }
}

impl Setup {
    /// The game the setup gives, with the cards named.
    fn game(&self, cards: &Cards) -> Result<Game, String> {
        let mut game = Game::new(&RULES, self.players.len(), 0, Stream::game(0, 0));
        game.set_turn(self.active, 1);
        game.step = PHASES
            .iter()
            .chain(&combat::STEPS)
            .find(|step| **step == self.step)
            .ok_or(format!("no step is named {}", self.step))?;
        for (player, seat) in self.players.iter().enumerate() {
            let hero = cards.get(&seat.hero)?;
            let printed = i32::try_from(hero.life.unwrap_or(0)).unwrap_or(i32::MAX);
            game.player_mut(player).life = seat.life.unwrap_or(printed);
            game.add_card(player, hero, Zone::BATTLEFIELD);
            let arena: Result<Vec<_>, String> =
                seat.arena.iter().map(|item| cards.get(item)).collect();
            for card in equipped(&arena?) {
                game.add_card(player, card, Zone::BATTLEFIELD);
            }
            let zones = [
                (&seat.hand, Zone::HAND),
                (&seat.arsenal, crate::arsenal()),
                (&seat.graveyard, Zone::GRAVEYARD),
                (&seat.pitch, crate::pitch()),
            ];
            for (listed, zone) in zones {
                for item in listed {
                    game.add_card(player, cards.get(item)?, zone);
                }
            }
            for item in seat.deck.iter().rev() {
                game.add_card(player, cards.get(item)?, Zone::LIBRARY);
            }
            for item in &seat.macros {
                game.add_unowned(player, cards.get(item)?);
            }
            let acting = player == self.active && self.step == "action";
            game.player_mut(player).actions = seat.actions.unwrap_or(u32::from(acting));
            game.player_mut(player)
                .mana
                .add(&Mana::colourless(seat.resources), false);
        }
        Ok(game)
    }
}

/// The object of a card in a player's zones, or in the arena or on the stack.
fn find(game: &Game, cards: &Cards, player: usize, item: &str, zones: &[Zone]) -> Option<ObjectId> {
    let mut found = zones
        .iter()
        .flat_map(|zone| game.zone(*zone, player).iter());
    found.find(|id| cards.is(game, **id, item)).copied()
}

/// Take one step of a scenario and return what went wrong in it.
fn take(game: &mut Game, cards: &Cards, step: &Step) -> Vec<String> {
    let script = |answers: &[Answer]| Scripted {
        cards,
        answers: Answers::new(answers),
    };
    match step {
        Step::Play {
            player,
            card,
            back,
            choose,
        } => {
            let Some(id) = find(game, cards, *player, card, &[Zone::HAND, crate::arsenal()]) else {
                return vec![format!(
                    "{card} is not in the hand or arsenal of player {player}"
                )];
            };
            let wanted = Choice::Cast {
                card: id,
                alternative: None,
                back: *back,
                fused: false,
            };
            if !game.actions(*player).contains(&wanted) {
                return vec![format!("player {player} cannot play {card}")];
            }
            act(
                game,
                *player,
                &wanted,
                script(choose),
                &format!("playing {card}"),
            )
        }
        Step::Activate {
            player,
            card,
            choose,
        } => {
            let id = find(game, cards, *player, card, &[Zone::BATTLEFIELD]);
            let activates = |option: &Choice| matches!(option, Choice::Activate { source, .. } if Some(*source) == id);
            let Some(wanted) = game.actions(*player).into_iter().find(activates) else {
                return vec![format!("player {player} cannot activate {card}")];
            };
            act(
                game,
                *player,
                &wanted,
                script(choose),
                &format!("activating {card}"),
            )
        }
        Step::Pass { times, choose } => {
            let mut chooser = script(choose);
            let done = (0..*times).try_for_each(|_| pass(game, &mut chooser));
            chooser.finish(done)
        }
        Step::EndTurn { choose } => {
            let mut chooser = script(choose);
            let done = end_turn(game, &mut chooser);
            chooser.finish(done)
        }
        Step::Start { choose } => {
            let mut chooser = script(choose);
            start(game, &mut chooser);
            chooser.finish(Ok(()))
        }
        Step::Turns { count, choose } => {
            let mut chooser = script(choose);
            for _ in 0..*count {
                if !game.over() {
                    turn(game, &mut chooser);
                    game.set_turn(game.next_player(game.active), game.turn);
                }
            }
            chooser.finish(Ok(()))
        }
        Step::Expect(expect) => expect.check(game, cards),
        Step::Deck(deck) => deck.check(cards),
    }
}

/// Take an action, settle the game, and say what went wrong: that it was undone, and the
/// answers no question asked for.
fn act(
    game: &mut Game,
    player: usize,
    action: &Choice,
    mut chooser: Scripted,
    what: &str,
) -> Vec<String> {
    let done = game.act(player, action, &mut chooser);
    game.settle(&mut chooser);
    chooser.finish(done.map_err(|_| format!("{what} was undone")))
}

/// Every player passes in a row once.
fn pass(game: &mut Game, chooser: &mut dyn Chooser) -> Result<(), String> {
    if game.over() {
        return Err("the game is over".to_owned());
    }
    if game.stack().is_empty() {
        if !combat::advance(game, chooser) {
            return Err("the action phase would end: take the end of the turn".to_owned());
        }
    } else if !(game.rules.resolve)(game, chooser) {
        combat::advance(game, chooser);
    }
    game.settle(chooser);
    Ok(())
}

/// The action phase ends, every player passing, the end phase is played, and the next
/// player's turn begins.
fn end_turn(game: &mut Game, chooser: &mut dyn Chooser) -> Result<(), String> {
    while game.step != "action" || !game.chain().is_empty() || !game.stack().is_empty() {
        pass(game, chooser)?;
    }
    end_phase(game, chooser);
    game.set_turn(game.next_player(game.active), game.turn);
    Ok(())
}

impl DeckCheck {
    /// Check the deck against its format, and compare the problems found with those
    /// expected.
    fn check(&self, cards: &Cards) -> Vec<String> {
        let built = || -> Result<Vec<&str>, String> {
            let format =
                format(&self.format).ok_or(format!("no format is named {}", self.format))?;
            let listed: Result<Vec<_>, String> =
                self.arena.iter().map(|item| cards.get(item)).collect();
            let mut deck = Deck {
                hero: cards.get(&self.hero)?,
                arena: listed?,
                cards: Vec::new(),
            };
            for listed in &self.cards {
                deck.cards
                    .extend(std::iter::repeat_n(cards.get(&listed.card)?, listed.copies));
            }
            let weapons: Vec<Vec<&str>> = (self.legends.iter().flatten())
                .map(|given| given.weapons.iter().map(String::as_str).collect())
                .collect();
            let given: Option<Vec<Legend>> = self.legends.as_ref().map(|legends| {
                (legends.iter().zip(&weapons))
                    .map(|(given, weapons)| Legend {
                        hero: &given.hero,
                        young: given.young,
                        points: given.points,
                        weapons,
                    })
                    .collect()
            });
            let legends = given.as_deref().unwrap_or(LEGENDS);
            let mut found: Vec<&str> = problems(format, &deck, legends)
                .iter()
                .map(|problem| problem.code)
                .collect();
            found.sort_unstable();
            Ok(found)
        };
        let found = match built() {
            Ok(found) => found,
            Err(problem) => return vec![problem],
        };
        let mut wanted: Vec<&str> = self.problems.iter().map(String::as_str).collect();
        wanted.sort_unstable();
        let mut differs = Expectations::default();
        differs.compare("the deck's problems", Some(&wanted), || found);
        differs.found()
    }
}

impl Expect {
    /// Every way the game differs from what is expected.
    fn check(&self, game: &Game, cards: &Cards) -> Vec<String> {
        let mut found = Expectations::default();
        let players = 0..game.players().len();
        found.life(game, self.life.as_ref());
        let sizes = [
            (Zone::HAND, &self.hand),
            (Zone::LIBRARY, &self.deck),
            (Zone::GRAVEYARD, &self.graveyard),
            (crate::pitch(), &self.pitch),
            (crate::arsenal(), &self.arsenal),
        ];
        for (zone, expected) in sizes {
            found.sizes(game, zone, expected.as_ref());
        }
        found.compare("the objects in each arena", self.arena.as_ref(), || {
            let held = players.clone().map(|player| controlled(game, player).len());
            held.collect()
        });
        found.compare("the action points", self.actions.as_ref(), || {
            game.players().iter().map(|player| player.actions).collect()
        });
        found.pool(game, "the resource points", self.resources.as_ref());
        let named = |ids: &[ObjectId]| -> Vec<String> {
            let names = ids
                .iter()
                .filter_map(|id| cards.item(game, *id).or_else(|| game.name(*id)));
            names.collect()
        };
        found.compare("the combat chain", self.chain.as_ref(), || {
            named(game.chain())
        });
        found.compare("the defending cards", self.defending.as_ref(), || {
            let defending = combat::attack(game).map(|attack| combat::defending(game, attack));
            named(&defending.unwrap_or_default())
        });
        found.compare("the stack", self.stack.as_ref(), || named(game.stack()));
        found.compare("the step", self.step.as_ref(), || game.step.to_owned());
        found.compare("the players who have lost", self.lost.as_ref(), || {
            players
                .clone()
                .filter(|seat| game.player(*seat).lost)
                .collect()
        });
        found.drawn(game, self.drawn);
        found.compare("the top card of each deck", self.top.as_ref(), || {
            let tops = players
                .clone()
                .map(|seat| game.zone(Zone::LIBRARY, seat).last().copied());
            tops.map(|top| top.and_then(|id| cards.item(game, id)))
                .collect()
        });
        for placed in &self.zones {
            placed.check(game, cards, &mut found);
        }
        for (actions, able) in [(&self.can, true), (&self.cannot, false)] {
            for action in actions {
                action.check(game, cards, able, &mut found);
            }
        }
        found.found()
    }
}

impl Placed {
    /// Whether the card is in the zone named, with the counters and life given.
    fn check(&self, game: &Game, cards: &Cards, found: &mut Expectations) {
        let at = |zone: &str, counters: Option<&BTreeMap<Word, u32>>, life: Option<String>| {
            let counters = counters.map(|counters| format!(" with counters {counters:?}"));
            let life = life.map(|life| format!(" with life {life}"));
            format!(
                "in the {zone}{}{}",
                counters.unwrap_or_default(),
                life.unwrap_or_default()
            )
        };
        let expected = at(
            &self.zone,
            self.counters.as_ref(),
            self.life.map(|life| life.to_string()),
        );
        let objects = game
            .objects()
            .filter(|object| cards.is(game, object.id, &self.card));
        let held: Vec<String> = objects
            .map(|object: &Object| {
                let counters = counted(&object.counters);
                let counters = self.counters.as_ref().map(|_| &counters);
                let left = life(game, object.id).map_or("none".to_owned(), |life| life.to_string());
                at(
                    game.rules.zones.called(object.zone),
                    counters,
                    self.life.map(|_| left),
                )
            })
            .collect();
        let got = if held.contains(&expected) {
            expected.clone()
        } else {
            format!("{held:?}")
        };
        found.differs(&self.card, expected, got);
    }
}

impl Action {
    /// Whether the player may play or activate the card, as expected.
    fn check(&self, game: &Game, cards: &Cards, able: bool, found: &mut Expectations) {
        let is = |id: &ObjectId, item: &Option<String>| {
            item.as_ref().is_some_and(|item| cards.is(game, *id, item))
        };
        let offered = game.actions(self.player).iter().any(|option| match option {
            Choice::Cast { card, back, .. } => *back == self.back && is(card, &self.play),
            Choice::Activate { source, .. } => is(source, &self.activate),
            _ => false,
        });
        let what = self.play.as_ref().or(self.activate.as_ref());
        let what = format!(
            "whether player {} may play {}",
            self.player,
            what.map_or("", String::as_str)
        );
        found.differs(what, able, offered);
    }
}
