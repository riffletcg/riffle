//! Magic's scenarios: how a scenario sets up a game of Magic, and what each of its steps
//! does. What every game's scenarios share is in `riffle_engine::scenario`.

use std::collections::BTreeMap;

use riffle_engine::mana::{Mana, Pool, kind};
use riffle_engine::rng::Stream;
use riffle_engine::scenario::{self, Answers, Expectations, Script, counted, is_target};
use riffle_engine::{
    Asked, Asks, Choice, Chooser, Decision, Extension, Game, Object, ObjectId, Target, Zone,
};
use serde::Deserialize;

use crate::state::State;
use crate::{
    STEPS, cleanup, combat, new_commander_game, new_game, play, restart, start, turn_based,
    turn_until,
};
use riffle_engine::library::Library;
use riffle_engine::{Word, Words};

/// Magic's part of its scenarios.
pub struct Magic;

/// A scenario of Magic.
pub type Scenario = scenario::Scenario<Magic>;

impl Script for Magic {
    type Setup = Setup;
    type Step = Step;

    fn set_up(setup: &Setup, library: &Library) -> Result<Game, String> {
        setup.game(library)
    }

    fn take(step: &Step, game: &mut Game, _: &Library) -> Vec<String> {
        take(game, step)
    }
}

/// The game as a scenario begins: whose turn it is, its step, each player's side, the range
/// of influence, and the time of day.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    #[serde(default)]
    active: usize,
    #[serde(default = "main")]
    step: String,
    players: Vec<Seat>,
    /// How many seats away a player's range of influence reaches, for the limited range of
    /// influence option (801); unlimited unless given.
    #[serde(default)]
    range: Option<usize>,
    #[serde(default)]
    time: Time,
}

/// Whether it is day, night, or neither (732).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Time {
    #[default]
    Neither,
    Day,
    Night,
}

impl Time {
    fn of(day: Option<bool>) -> Self {
        match day {
            None => Time::Neither,
            Some(true) => Time::Day,
            Some(false) => Time::Night,
        }
    }

    fn day(self) -> Option<bool> {
        match self {
            Time::Neither => None,
            Time::Day => Some(true),
            Time::Night => Some(false),
        }
    }
}

fn main() -> String {
    "precombat_main".to_owned()
}

/// One player's side as the scenario begins. A library is listed from its top card down.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Seat {
    life: Option<i32>,
    battlefield: Vec<Placed>,
    hand: Vec<String>,
    graveyard: Vec<String>,
    exile: Vec<String>,
    library: Vec<String>,
    /// The cards outside the game the player may bring in (400.11a).
    sideboard: Vec<String>,
    /// The player's commander, in the command zone. When every player has one, the game is
    /// a Commander game, and each player's life is 40 unless given.
    commander: Option<String>,
    mana: String,
    /// The counters the player has, such as poison.
    counters: BTreeMap<Word, u32>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
enum Placed {
    Name(String),
    With(Placement),
}

/// A permanent's card and its state as a scenario begins.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Placement {
    card: String,
    #[serde(default)]
    tapped: bool,
    #[serde(default)]
    counters: BTreeMap<Word, u32>,
    #[serde(default)]
    attached_to: Option<String>,
    #[serde(default)]
    damage: u32,
    /// The level of a Class (717).
    #[serde(default)]
    level: u32,
}

/// One step of a scenario of Magic.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// Cast a card, as its other face with `back`, and as both halves of a split card with
    /// `fused`. With `illegal`, the cast is expected to prove illegal as it is made, and to be
    /// undone (734.1).
    Cast {
        player: usize,
        card: String,
        #[serde(default)]
        alternative: Option<String>,
        #[serde(default)]
        back: bool,
        #[serde(default)]
        fused: bool,
        #[serde(default)]
        choose: Vec<Answer>,
        #[serde(default)]
        illegal: bool,
    },
    /// Activate an ability of a permanent: its first that can be activated, or a later
    /// one by number.
    Activate {
        player: usize,
        card: String,
        #[serde(default)]
        ability: usize,
        #[serde(default)]
        choose: Vec<Answer>,
    },
    /// Play a land, as its other face with `back`.
    Play {
        player: usize,
        card: String,
        #[serde(default)]
        back: bool,
    },
    /// Turn a face-down permanent, named by the card it is, face up: for its mana cost with
    /// `mana_cost`, and for the cost its own ability names otherwise.
    TurnFaceUp {
        player: usize,
        card: String,
        #[serde(default)]
        mana_cost: bool,
        #[serde(default)]
        choose: Vec<Answer>,
    },
    /// Every player passes, and the top of the stack resolves.
    Resolve {
        #[serde(default = "scenario::once")]
        times: u32,
        #[serde(default)]
        choose: Vec<Answer>,
    },
    /// A step begins: its turn-based actions are done, and what triggers is put on the
    /// stack. No player gets priority.
    Begin {
        step: String,
        #[serde(default)]
        choose: Vec<Answer>,
    },
    /// Every creature leaves combat, as when the combat phase ends.
    EndCombat {},
    EndTurn {
        #[serde(default)]
        choose: Vec<Answer>,
    },
    /// The player takes a turn, every player passing whenever they get priority: the whole
    /// turn, or as far as the step named, which begins as `begin` has a step begin.
    Turn {
        player: usize,
        #[serde(default)]
        until: Option<String>,
        #[serde(default)]
        choose: Vec<Answer>,
    },
    /// The game is played from its first turn for this many turns, the active player
    /// going first and every player passing whenever they get priority.
    Turns {
        count: u32,
        #[serde(default)]
        choose: Vec<Answer>,
    },
    /// Every player passes whenever they get priority until the stack is empty, what
    /// resolves putting more on it as it may; a loop no player stops is a draw (104.4b).
    Pass {
        #[serde(default)]
        choose: Vec<Answer>,
    },
    /// The game an effect has restarted begins again (728.1).
    Restart {
        #[serde(default)]
        choose: Vec<Answer>,
    },
    /// The game starts: each player may reveal a companion, then draws an opening hand and
    /// takes mulligans.
    Start {
        #[serde(default)]
        choose: Vec<Answer>,
    },
    Expect(Box<Expect>),
}

/// A scripted answer. Most answer the next decision that has more than one option, in
/// order. The answers about one creature in combat are found by the creature whenever its
/// question comes, and a creature with none does not attack or block and assigns its
/// damage as the first option offered. An object is named, and where two share a name,
/// `Name (player 1)` is the one that player controls.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// An object, or `player 0`.
    Target(String),
    Object(String),
    Yes,
    No,
    /// Tap the named permanent for mana towards the cost being paid.
    Tap(String),
    Colour(char),
    /// A value for X, or a mode by its place.
    Number(u32),
    /// Spend mana of this kind on the next generic mana of a cost.
    Spend(char),
    /// Pay a cost's two-way symbols the way with this place among the ways offered.
    Way(u32),
    /// Put the triggered ability of the named object on the stack next.
    Order(String),
    /// The named creature attacks the player or permanent named.
    Attack {
        creature: String,
        attacks: String,
    },
    /// The named creature blocks the attacker named.
    Block {
        creature: String,
        blocks: String,
    },
    /// The named creature assigns this much combat damage to the creature named.
    Assign {
        from: String,
        to: String,
        amount: u32,
    },
    /// The option with this place among those offered, counted from zero: for a choice
    /// between objects that share a name and a controller.
    Place(usize),
}

/// Whether an object is the one a scenario names.
fn named(game: &Game, id: ObjectId, text: &str) -> bool {
    let (name, controller) = match text
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once(" (player "))
    {
        Some((name, seat)) => (name, seat.parse::<usize>().ok()),
        None => (text, None),
    };
    let held = |seat| game.chars(id).is_some_and(|chars| chars.controller == seat);
    game.name(id).as_deref() == Some(name) && controller.is_none_or(held)
}

impl Answer {
    fn fits(&self, game: &Game, option: &Choice) -> bool {
        let named = |id: ObjectId, name: &str| named(game, id, name);
        match (self, option) {
            (
                Answer::Target(text) | Answer::Attack { attacks: text, .. },
                Choice::Target(target),
            ) => is_target(target, text, named),
            (Answer::Object(name) | Answer::Order(name), Choice::Object(id))
            | (Answer::Tap(name), Choice::Activate { source: id, .. })
            | (Answer::Block { blocks: name, .. }, Choice::Object(id)) => named(*id, name),
            (Answer::Yes, Choice::Yes) | (Answer::No, Choice::No) => true,
            (Answer::Colour(letter) | Answer::Spend(letter), Choice::Mana(at)) => {
                kind(*letter) == Some(*at)
            }
            (Answer::Number(wanted) | Answer::Way(wanted), Choice::Number(number)) => {
                wanted == number
            }
            (Answer::Assign { amount, .. }, Choice::Number(number)) => amount == number,
            _ => false,
        }
    }
}

/// Answers decisions from a scenario's script, and notes every decision the script did not
/// fit.
struct Scripted(Answers<Answer>);

impl Chooser for Scripted {
    fn choose(&mut self, game: &Game, decision: &Decision) -> usize {
        // Paying is automatic unless the script says what to tap next, and so is every
        // choice of how to pay and in what order unless the script speaks to it next.
        let next = self.0.next();
        let automatic = match &decision.asked {
            Asked::Priority => true,
            Asked::Mana => !matches!(next, Some(Answer::Tap(_))),
            Asked::Spend => !matches!(next, Some(Answer::Spend(_))),
            Asked::Way => !matches!(next, Some(Answer::Way(_))),
            Asked::Order => !matches!(next, Some(Answer::Order(_))),
            _ => false,
        };
        if automatic {
            return 0;
        }
        // An answer about a creature in combat is found by the creature.
        let about = |answer: &Answer| match (&decision.asked, answer) {
            (Asked::Attack(id), Answer::Attack { creature, .. })
            | (Asked::Block(id), Answer::Block { creature, .. }) => named(game, *id, creature),
            (
                Asked::Assign {
                    from: id,
                    to: Target::Object(other),
                },
                Answer::Assign { from, to, .. },
            ) => named(game, *id, from) && named(game, *other, to),
            _ => false,
        };
        let combat = matches!(
            decision.asked,
            Asked::Attack(_) | Asked::Block(_) | Asked::Assign { .. }
        );
        let answer = if combat {
            let Some(answer) = self.0.take_first(about) else {
                let stays = decision
                    .options
                    .iter()
                    .position(|option| *option == Choice::No);
                return stays.unwrap_or(0);
            };
            Some(answer)
        } else {
            self.0.take()
        };
        let Some(answer) = answer else {
            self.0.note(format!("nothing answers {:?}", decision.asked));
            return 0;
        };
        let place = match answer {
            Answer::Place(place) => Some(place).filter(|place| *place < decision.options.len()),
            _ => decision
                .options
                .iter()
                .position(|option| answer.fits(game, option)),
        };
        place.unwrap_or_else(|| {
            self.0.note(format!(
                "{answer:?} is not an option for {:?}",
                decision.asked
            ));
            0
        })
    }
}

/// What must be true of the game. Only what is named is checked.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Expect {
    life: Option<Vec<i32>>,
    /// The mana in each player's pool, as a count.
    pool: Option<Vec<u32>>,
    /// The number of cards in each player's hand, and in each library.
    hand: Option<Vec<usize>>,
    library: Option<Vec<usize>>,
    graveyard: Option<Vec<usize>>,
    /// The counters each player has.
    counters: Option<Vec<BTreeMap<Word, u32>>>,
    /// Whether each player has lost, and whether the game is a draw.
    lost: Option<Vec<bool>>,
    drawn: Option<bool>,
    /// The player who has won: the one left in the game.
    winner: Option<usize>,
    battlefield: Vec<Permanent>,
    /// Names of which nothing is on the battlefield.
    absent: Vec<String>,
    /// Names of which nothing is in any zone, as of the cards of a player who has left the
    /// game.
    nowhere: Vec<String>,
    zones: Vec<Held>,
    /// The names on the stack, top first.
    stack: Option<Vec<String>>,
    can: Vec<Act>,
    cannot: Vec<Act>,
    /// Blocks the rules allow, and blocks they forbid, by what the two creatures are.
    can_block: Vec<Blocks>,
    cannot_block: Vec<Blocks>,
    /// Permanents that could be declared as attackers now, and ones that could not.
    can_attack: Vec<String>,
    cannot_attack: Vec<String>,
    time: Option<Time>,
    /// Cards revealed where they are, by name (701.20).
    revealed: Vec<String>,
    /// Permanents phased out, by name (702.26).
    phased_out: Vec<String>,
    /// The player whose turn it is.
    active: Option<usize>,
    /// The player who makes the active player's decisions (724.5).
    deciding: Option<usize>,
    /// For each seat, the players whose hands it sees (724.4).
    hands: Option<Vec<Vec<usize>>>,
}

/// A permanent on the battlefield with these values; `count` says how many, one or more
/// unless given.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Permanent {
    name: String,
    count: Option<usize>,
    controller: Option<usize>,
    power: Option<i32>,
    toughness: Option<i32>,
    types: Option<Vec<String>>,
    subtypes: Option<Vec<String>>,
    /// How many abilities it has.
    abilities: Option<usize>,
    tapped: Option<bool>,
    counters: Option<BTreeMap<Word, u32>>,
    level: Option<u32>,
    colours: Option<Vec<String>>,
    supertypes: Option<Vec<String>>,
    /// Keywords it has, and keywords it does not have.
    keywords: Vec<String>,
    not_keywords: Vec<String>,
    damage: Option<u32>,
    /// The name of what it is attached to; the empty name for nothing.
    attached_to: Option<String>,
    attacking: Option<bool>,
    blocking: Option<bool>,
    token: Option<bool>,
}

/// A creature and an attacker it might block.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Blocks {
    creature: String,
    blocks: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Held {
    card: String,
    zone: Zone,
    /// The counters it has there, when given.
    #[serde(default)]
    counters: Option<BTreeMap<Word, u32>>,
    /// The player who owns it, as of a designation the player holds.
    #[serde(default)]
    owner: Option<usize>,
    /// The room of a dungeon its venture marker is in.
    #[serde(default)]
    room: Option<u32>,
    /// Its place in its owner's library or graveyard, counted from the top: the top card of
    /// a library, or the card last put into a graveyard, is 0.
    #[serde(default)]
    place: Option<usize>,
    /// Its colours there.
    #[serde(default)]
    colours: Option<Vec<String>>,
}

/// Something a player may or may not do with priority.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Act {
    player: usize,
    cast: Option<String>,
    activate: Option<String>,
    play: Option<String>,
    /// A face-down permanent to turn face up, named by the card it is.
    turn_face_up: Option<String>,
    /// What the spell cast or the ability activated would target, `player N` or a
    /// permanent's name: the action is open only if the rules let it target that.
    target: Option<String>,
    /// The alternative cost the spell is cast for, by its name: the cast is open only if
    /// it may be cast that way.
    alternative: Option<String>,
}

impl Act {
    /// The actions open to the player that are this one.
    fn among(&self, game: &Game) -> Vec<Choice> {
        let named = |id: &ObjectId, name: &Option<String>| {
            name.as_ref().is_some_and(|name| named(game, *id, name))
        };
        let fits = |action: &Choice| match action {
            Choice::Cast {
                card, alternative, ..
            } => {
                let way = self.alternative.as_deref();
                named(card, &self.cast)
                    && way.is_none_or(|way| alternative.as_deref() == Some(way))
                    && self.aims(game, *card)
            }
            Choice::Activate { source, .. } => {
                named(source, &self.activate) && self.aims(game, *source)
            }
            Choice::PlayLand { card, .. } => named(card, &self.play),
            Choice::TurnFaceUp { card, .. } => {
                let printed = game.object(*card).map(|object| &object.printed.name);
                printed.is_some_and(|name| self.turn_face_up.as_ref() == Some(name))
            }
            _ => false,
        };
        game.actions(self.player).into_iter().filter(fits).collect()
    }

    /// Whether a spell or ability from the source may target what the act names, as far as
    /// what the target is goes, such as its protection (702.16b); true when it names none.
    fn aims(&self, game: &Game, source: ObjectId) -> bool {
        self.target.as_ref().is_none_or(|text| {
            let players = (0..game.players().len()).map(Target::Player);
            let objects = game.battlefield().iter().copied().map(Target::Object);
            players.chain(objects).any(|target| {
                is_target(&target, text, |id, text| named(game, id, text))
                    && (game.rules.allows)(
                        game,
                        Asks::Target {
                            source,
                            controller: self.player,
                            target,
                        },
                    )
            })
        })
    }
}

impl Setup {
    /// The game the setup gives, with the release's behaviours.
    fn game(&self, library: &Library) -> Result<Game, String> {
        let stream = Stream::game(0, 0);
        let card = |name: &String| {
            library
                .named(name)
                .ok_or(format!("no behaviour is named {name}"))
        };
        // A game in which every player has a commander is a Commander game.
        let named: Vec<_> = self
            .players
            .iter()
            .map(|seat| seat.commander.as_ref().map(card))
            .collect();
        let commanders: Option<Vec<_>> = named
            .into_iter()
            .collect::<Option<Result<Vec<_>, _>>>()
            .transpose()?;
        let mut game = match &commanders {
            Some(commanders) => {
                let decks: Vec<_> = commanders
                    .iter()
                    .map(|commander| (vec![commander.clone()], Vec::new()))
                    .collect();
                new_commander_game(&decks, stream)
            }
            None => new_game(&vec![Vec::new(); self.players.len()], stream),
        };
        let mut attachments = Vec::new();
        for (player, seat) in self.players.iter().enumerate() {
            let mana = Mana::parse(&seat.mana)?;
            let held = game.player_mut(player);
            held.life = seat.life.unwrap_or(held.life);
            held.mana = Pool {
                mana,
                snow: Mana::default(),
            };
            held.counters = seat.counters.clone();
            for placed in &seat.battlefield {
                let placed = match placed {
                    Placed::Name(card) => Placement {
                        card: card.clone(),
                        ..Placement::default()
                    },
                    Placed::With(placed) => placed.clone(),
                };
                let id = game.add_card(player, card(&placed.card)?, Zone::BATTLEFIELD);
                let object = game.object_mut(id).expect("it was just added");
                (object.tapped, object.damage, object.level) =
                    (placed.tapped, placed.damage, placed.level);
                object.counters.extend(placed.counters);
                attachments.extend(placed.attached_to.map(|host| (id, host)));
            }
            if let Some(name) = seat.commander.as_ref().filter(|_| commanders.is_none()) {
                let id = game.add_card(player, card(name)?, Zone::COMMAND);
                let number = game.object(id).and_then(|object| object.card);
                if let Some(number) = number {
                    State::of_mut(&mut game).add_commander(number);
                }
            }
            let zones = [
                (Zone::HAND, &seat.hand),
                (Zone::GRAVEYARD, &seat.graveyard),
                (Zone::EXILE, &seat.exile),
                (Zone::SIDEBOARD, &seat.sideboard),
            ];
            for (zone, names) in zones {
                for name in names {
                    game.add_card(player, card(name)?, zone);
                }
            }
            for name in seat.library.iter().rev() {
                game.add_card(player, card(name)?, Zone::LIBRARY);
            }
        }
        for (id, host) in attachments {
            let players = (0..game.players().len()).map(Target::Player);
            let objects = game.battlefield().iter().copied().map(Target::Object);
            let mut hosts = players.chain(objects);
            let found = hosts.find(|other| {
                is_target(other, &host, |other, text| {
                    game.name(other).as_deref() == Some(text)
                })
            });
            let host = found.ok_or(format!(
                "{host} is not a player or on the battlefield to be attached to"
            ))?;
            game.object_mut(id).expect("it was just added").attached_to = Some(host);
        }
        // Every permanent has been where it is since before its controller's turn began.
        let now = game.tick();
        for player in 0..game.players().len() {
            game.player_mut(player).turn_began = now;
        }
        game.set_turn(self.active, 1);
        let magic = State::of_mut(&mut game);
        magic.set_range(self.range);
        magic.set_time(self.time.day());
        game.step = step_named(&self.step)?;
        Ok(game)
    }
}

fn step_named(name: &str) -> Result<&'static str, String> {
    STEPS
        .iter()
        .copied()
        .find(|step| *step == name)
        .ok_or(format!("{name} is not a step"))
}

/// Take one of the actions open to a player that are `about` and that `way` picks out, the
/// one with this place among them, and return what went wrong: that none is open, that it
/// proved illegal and was undone, or, with `illegal`, that it did not.
fn act(
    game: &mut Game,
    about: Act,
    way: impl Fn(&Choice) -> bool,
    (number, illegal): (usize, bool),
    answers: &[Answer],
    what: &str,
) -> Vec<String> {
    let Some(action) = about.among(game).into_iter().filter(way).nth(number) else {
        return vec![format!(
            "player {} may not {what} that way now",
            about.player
        )];
    };
    let mut script = Scripted(Answers::new(answers));
    let done = game.act(about.player, &action, &mut script);
    game.settle(&mut script);
    let wrong = match (done.is_err(), illegal) {
        (true, false) => Some(format!("to {what} proved illegal and was undone")),
        (false, true) => Some(format!("to {what} was legal, not undone")),
        _ => None,
    };
    wrong.into_iter().chain(script.0.problems()).collect()
}

/// Play a part of the rules with a script's answers, settle the game, and return what went
/// wrong.
fn scripted(
    game: &mut Game,
    answers: &[Answer],
    part: impl FnOnce(&mut Game, &mut Scripted),
) -> Vec<String> {
    let mut script = Scripted(Answers::new(answers));
    part(game, &mut script);
    game.settle(&mut script);
    script.0.problems()
}

/// Take one step of a scenario and return what went wrong in it.
fn take(game: &mut Game, step: &Step) -> Vec<String> {
    match step {
        Step::Cast {
            player,
            card,
            alternative,
            back,
            fused,
            choose,
            illegal,
        } => {
            let about = Act {
                player: *player,
                cast: Some(card.clone()),
                ..Act::default()
            };
            let way = |action: &Choice| matches!(action, Choice::Cast { alternative: with, back: face, fused: both, .. } if with == alternative && face == back && both == fused);
            act(
                game,
                about,
                way,
                (0, *illegal),
                choose,
                &format!("cast {card}"),
            )
        }
        Step::Activate {
            player,
            card,
            ability,
            choose,
        } => {
            let about = Act {
                player: *player,
                activate: Some(card.clone()),
                ..Act::default()
            };
            act(
                game,
                about,
                |_| true,
                (*ability, false),
                choose,
                &format!("activate {card}"),
            )
        }
        Step::Play { player, card, back } => {
            let about = Act {
                player: *player,
                play: Some(card.clone()),
                ..Act::default()
            };
            let face = |action: &Choice| matches!(action, Choice::PlayLand { back: face, .. } if face == back);
            act(game, about, face, (0, false), &[], &format!("play {card}"))
        }
        Step::TurnFaceUp {
            player,
            card,
            mana_cost,
            choose,
        } => {
            let about = Act {
                player: *player,
                turn_face_up: Some(card.clone()),
                ..Act::default()
            };
            let way = |action: &Choice| matches!(action, Choice::TurnFaceUp { mana_cost: by, .. } if by == mana_cost);
            act(
                game,
                about,
                way,
                (0, false),
                choose,
                &format!("turn {card} face up"),
            )
        }
        Step::Resolve { times, choose } => scripted(game, choose, |game, script| {
            for _ in 0..*times {
                game.settle(script);
                game.resolve_top(script);
            }
        }),
        Step::Begin { step, choose } => match step_named(step) {
            Ok(step) => scripted(game, choose, |game, script| {
                if game.begin(step, script) {
                    turn_based(game, step, script);
                }
            }),
            Err(problem) => vec![problem],
        },
        Step::EndCombat {} => {
            combat::end_combat(game);
            Vec::new()
        }
        Step::EndTurn { choose } => scripted(game, choose, |game, script| cleanup(game, script)),
        Step::Turn {
            player,
            until,
            choose,
        } => match until.as_deref().map(step_named).transpose() {
            Ok(until) => scripted(game, choose, |game, script| {
                game.set_turn(*player, game.turn);
                turn_until(game, script, false, until);
            }),
            Err(problem) => vec![problem],
        },
        Step::Turns { count, choose } => scripted(game, choose, |game, script| {
            let until = game.turns_played + count;
            game.set_turn(game.active, 0);
            play(game, script, until);
        }),
        Step::Pass { choose } => scripted(game, choose, |game, script| game.run_priority(script)),
        Step::Restart { choose } => scripted(game, choose, |game, script| {
            restart(game, script);
        }),
        Step::Start { choose } => {
            let mut script = Scripted(Answers::new(choose));
            start(game, &mut script);
            script.0.problems()
        }
        Step::Expect(expect) => expect.check(game),
    }
}

impl Expect {
    /// Every way the game differs from what is expected.
    fn check(&self, game: &Game) -> Vec<String> {
        let mut found = Expectations::default();
        found.life(game, self.life.as_ref());
        found.pool(game, "the mana in each pool", self.pool.as_ref());
        let sizes = [
            (Zone::HAND, &self.hand),
            (Zone::LIBRARY, &self.library),
            (Zone::GRAVEYARD, &self.graveyard),
        ];
        for (zone, expected) in sizes {
            found.sizes(game, zone, expected.as_ref());
        }
        found.compare(
            "the counters each player has",
            self.counters.as_ref(),
            || {
                let players = game.players().iter();
                players.map(|player| counted(&player.counters)).collect()
            },
        );
        found.compare("who has lost", self.lost.as_ref(), || {
            game.players().iter().map(|player| player.lost).collect()
        });
        found.drawn(game, self.drawn);
        let winner = self.winner.map(Some);
        found.compare("the player who has won", winner.as_ref(), || game.winner());
        found.compare("the stack, top first,", self.stack.as_ref(), || {
            let names = game.stack().iter().rev().filter_map(|id| game.name(*id));
            names.collect()
        });
        found.compare("the time of day", self.time.as_ref(), || {
            Time::of(State::of(game).day())
        });
        found.compare("the active player", self.active.as_ref(), || game.active);
        found.compare(
            "who decides for the active player",
            self.deciding.as_ref(),
            || game.decider(game.active),
        );
        found.compare("the hands each seat sees", self.hands.as_ref(), || {
            let seats = 0..game.players().len();
            let sees = |seat| {
                let players = game.view(seat).players.into_iter().enumerate();
                players
                    .filter(|(_, player)| player.cards(Zone::HAND).is_some())
                    .map(|(at, _)| at)
                    .collect()
            };
            seats.map(sees).collect()
        });
        for permanent in &self.battlefield {
            permanent.check(game, &mut found);
        }
        for name in &self.absent {
            let there = game.battlefield().iter();
            let there = there.filter(|id| game.name(**id).as_deref() == Some(name));
            let what = format!("the number of {name} on the battlefield");
            found.differs(what, 0, there.count());
        }
        for held in &self.zones {
            held.check(game, &mut found);
        }
        let printed = |id: &ObjectId, name: &str| {
            game.object(*id)
                .is_some_and(|object| object.printed.name == name)
        };
        for name in &self.revealed {
            let mut shown = game.objects().filter(|object| object.revealed);
            let shown = shown.any(|object| printed(&object.id, name));
            found.differs(format!("whether {name} is revealed"), true, shown);
        }
        for name in &self.phased_out {
            let out = game.phased_out().iter().any(|id| printed(id, name));
            found.differs(format!("whether {name} is phased out"), true, out);
        }
        for name in &self.nowhere {
            let what = format!("the zones {name} is in");
            found.differs(what, "[]", format!("{:?}", zones_of(game, name)));
        }
        self.acts(game, &mut found);
        self.combat(game, &mut found);
        found.found()
    }

    /// Whether each player may take the actions named, and may not take the others.
    fn acts(&self, game: &Game, found: &mut Expectations) {
        for (acts, able) in [(&self.can, true), (&self.cannot, false)] {
            for act in acts {
                let open = !act.among(game).is_empty();
                found.differs(
                    format!("whether player {} may {act:?}", act.player),
                    able,
                    open,
                );
            }
        }
    }

    /// Whether each creature named may attack or block, and may not as named.
    fn combat(&self, game: &Game, found: &mut Expectations) {
        let find = |name: &String| game.battlefield().iter().find(|id| named(game, **id, name));
        for (names, able) in [(&self.can_attack, true), (&self.cannot_attack, false)] {
            for name in names {
                let open = find(name).is_some_and(|id| combat::can_attack(game, *id));
                found.differs(format!("whether {name} may attack"), able, open);
            }
        }
        for (pairs, able) in [(&self.can_block, true), (&self.cannot_block, false)] {
            for pair in pairs {
                let open = find(&pair.creature).zip(find(&pair.blocks)).is_some_and(
                    |(blocker, attacker)| combat::can_block(game, *blocker, *attacker),
                );
                let what = format!("whether {} may block {}", pair.creature, pair.blocks);
                found.differs(what, able, open);
            }
        }
    }
}

impl Permanent {
    /// Whether as many permanents as expected are like this one.
    fn check(&self, game: &Game, found: &mut Expectations) {
        let fits = game
            .battlefield()
            .iter()
            .filter(|id| self.fits(game, **id))
            .count();
        let wanted = self
            .count
            .map_or("one or more".to_owned(), |count| count.to_string());
        let enough = self.count.map_or(fits > 0, |count| count == fits);
        let got = if enough {
            wanted.clone()
        } else {
            format!("{fits}; on the battlefield: {}", describe(game))
        };
        found.differs(
            format!("the number of permanents like {self:?}"),
            wanted,
            got,
        );
    }

    fn fits(&self, game: &Game, id: ObjectId) -> bool {
        let (Some(object), Some(chars)) = (game.object(id), game.derived().objects.get(&id)) else {
            return false;
        };
        *chars.name == *self.name
            && self
                .controller
                .is_none_or(|controller| controller == chars.controller)
            && self.power.is_none_or(|power| Some(power) == chars.power)
            && self
                .toughness
                .is_none_or(|toughness| Some(toughness) == chars.toughness)
            && same(&self.types, &chars.types)
            && same(&self.subtypes, &chars.subtypes)
            && self
                .abilities
                .is_none_or(|count| count == chars.abilities.len())
            && self.tapped.is_none_or(|tapped| tapped == object.tapped)
            && self.level.is_none_or(|level| level == object.level)
            && same(&self.colours, &chars.colours)
            && same(&self.supertypes, &chars.supertypes)
            && self
                .keywords
                .iter()
                .all(|word| chars.has_keyword(Word::new(word)))
            && !self
                .not_keywords
                .iter()
                .any(|word| chars.has_keyword(Word::new(word)))
            && self.damage.is_none_or(|damage| damage == object.damage)
            && self
                .attached_to
                .as_ref()
                .is_none_or(|host| match object.attached_to {
                    Some(held) => is_target(&held, host, |held, text| {
                        game.name(held).as_deref() == Some(text)
                    }),
                    None => host.is_empty(),
                })
            && self
                .attacking
                .is_none_or(|attacking| attacking == object.attacking.is_some())
            && self
                .blocking
                .is_none_or(|blocking| blocking != object.blocking.is_empty())
            && self.token.is_none_or(|token| token == object.token)
            && self
                .counters
                .as_ref()
                .is_none_or(|counters| *counters == counted(&object.counters))
    }
}

impl Held {
    /// Whether the card is in the zone, with the counters, owner, room, and place given.
    fn check(&self, game: &Game, found: &mut Expectations) {
        let fits = |object: &Object| {
            game.name(object.id).as_deref() == Some(&self.card)
                && (self.counters.as_ref())
                    .is_none_or(|wanted| *wanted == counted(&object.counters))
                && self.owner.is_none_or(|owner| owner == object.owner)
                && self.room.is_none_or(|room| Some(room) == object.room)
                && (self.place).is_none_or(|place| place_of(game, object) == Some(place))
                && game
                    .chars(object.id)
                    .is_some_and(|chars| same(&self.colours, &chars.colours))
        };
        let there = game
            .in_zone(self.zone)
            .filter_map(|id| game.object(id))
            .any(fits);
        let expected = match self.place {
            Some(place) => format!("in {:?}", [format!("{:?} at place {place}", self.zone)]),
            None => format!("in {:?}", self.zone),
        };
        let got = if there {
            expected.clone()
        } else {
            format!("in {:?}", zones_of(game, &self.card))
        };
        found.differs(&self.card, expected, got);
    }
}

/// Whether words held are those wanted, when any are.
fn same(wanted: &Option<Vec<String>>, held: &Words) -> bool {
    wanted
        .as_ref()
        .is_none_or(|wanted| wanted.iter().map(Word::from).collect::<Words>() == *held)
}

/// The place of a card in its owner's library or graveyard, counted from the top.
fn place_of(game: &Game, object: &Object) -> Option<usize> {
    let pile = game.zone(object.zone, object.owner);
    let ordered = matches!(object.zone, Zone::LIBRARY | Zone::GRAVEYARD);
    let place = pile.iter().rev().position(|other| *other == object.id);
    place.filter(|_| ordered)
}

/// The zones of every object with the name, with its place where its zone has an order.
fn zones_of(game: &Game, name: &str) -> Vec<String> {
    let named = game.objects().filter(|object| object.copiable.name == name);
    let one = |object: &Object| match place_of(game, object) {
        Some(place) => format!("{:?} at place {place}", object.zone),
        None => format!("{:?}", object.zone),
    };
    named.map(one).collect()
}

/// The battlefield in a line, for a message.
fn describe(game: &Game) -> String {
    let one = |id: &ObjectId| {
        let (object, chars) = (game.object(*id)?, game.derived().objects.get(id)?);
        let size = chars
            .power
            .zip(chars.toughness)
            .map(|(power, toughness)| format!(" {power}/{toughness}"));
        Some(format!(
            "{}{} (player {}, {:?}, {} abilities, counters {:?}{})",
            chars.name,
            size.unwrap_or_default(),
            chars.controller,
            chars.subtypes,
            chars.abilities.len(),
            object.counters,
            if object.tapped { ", tapped" } else { "" },
        ))
    };
    game.battlefield()
        .iter()
        .filter_map(one)
        .collect::<Vec<_>>()
        .join("; ")
}
