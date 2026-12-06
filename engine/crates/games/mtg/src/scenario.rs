//! Scenarios: a game set up by hand, steps taken in it, and the state the rules say must
//! follow. A scenario is data, so the same file tests a behaviour whoever wrote it, a
//! person or a parser, and runs wherever the engine does.

use std::collections::{BTreeMap, VecDeque};

use riffle_engine::mana::{Mana, Pool, kind};
use riffle_engine::{Asked, Choice, Chooser, Decision, Game, ObjectId, Target, Zone};
use serde::Deserialize;

use crate::{
    Library, STEPS, cleanup, combat, new_commander_game, new_game, play, start, turn_based,
    turn_until,
};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub name: String,
    /// The numbers of the rules the scenario shows.
    pub rules: Vec<String>,
    pub about: String,
    setup: Setup,
    steps: Vec<Step>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Setup {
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
    counters: BTreeMap<String, u32>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
enum Placed {
    Name(String),
    With {
        card: String,
        #[serde(default)]
        tapped: bool,
        #[serde(default)]
        counters: BTreeMap<String, u32>,
        #[serde(default)]
        attached_to: Option<String>,
        #[serde(default)]
        damage: u32,
        /// The level of a Class (717).
        #[serde(default)]
        level: u32,
    },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Step {
    /// Cast a card, as its other face with `back`, and as both halves of a split card with
    /// `fused`.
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
        #[serde(default = "once")]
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
    /// The game starts: each player may reveal a companion, then draws an opening hand and
    /// takes mulligans.
    Start {
        #[serde(default)]
        choose: Vec<Answer>,
    },
    Expect(Box<Expect>),
}

fn once() -> u32 {
    1
}

/// A scripted answer. Most answer the next decision that has more than one option, in
/// order. The answers about one creature in combat are found by the creature whenever its
/// question comes, and a creature with none does not attack or block and assigns its
/// damage as the first option offered. An object is named, and where two share a name,
/// `Name (player 1)` is the one that player controls.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Answer {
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
        let named = |id: &ObjectId, name: &str| named(game, *id, name);
        match (self, option) {
            (Answer::Target(text), Choice::Target(Target::Player(player))) => {
                *text == format!("player {player}")
            }
            (Answer::Target(name), Choice::Target(Target::Object(id)))
            | (Answer::Object(name), Choice::Object(id))
            | (Answer::Tap(name), Choice::Activate { source: id, .. }) => named(id, name),
            (Answer::Yes, Choice::Yes) | (Answer::No, Choice::No) => true,
            (Answer::Colour(letter) | Answer::Spend(letter), Choice::Mana(at)) => {
                kind(*letter) == Some(*at)
            }
            (Answer::Number(wanted) | Answer::Way(wanted), Choice::Number(number)) => {
                wanted == number
            }
            (Answer::Order(name), Choice::Object(id)) => named(id, name),
            (Answer::Attack { attacks, .. }, Choice::Target(Target::Player(player))) => {
                *attacks == format!("player {player}")
            }
            (Answer::Attack { attacks: name, .. }, Choice::Target(Target::Object(id)))
            | (Answer::Block { blocks: name, .. }, Choice::Object(id)) => named(id, name),
            (Answer::Assign { amount, .. }, Choice::Number(number)) => amount == number,
            _ => false,
        }
    }
}

/// Answers decisions from a script, and notes every decision the script did not fit.
#[derive(Default)]
struct Script {
    answers: VecDeque<Answer>,
    problems: Vec<String>,
}

impl Script {
    fn with(answers: &[Answer]) -> Self {
        Self {
            answers: answers.iter().cloned().collect(),
            problems: Vec::new(),
        }
    }

    /// What went wrong: the decisions the script did not fit, and the answers no decision
    /// asked for.
    fn problems(self) -> Vec<String> {
        let unused = self
            .answers
            .iter()
            .map(|answer| format!("nothing asked for {answer:?}"));
        self.problems.iter().cloned().chain(unused).collect()
    }
}

impl Chooser for Script {
    fn choose(&mut self, game: &Game, decision: &Decision) -> usize {
        // Paying is automatic unless the script says what to tap next, and so is every
        // choice of how to pay and in what order unless the script speaks to it next.
        let next = self.answers.front();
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
            let Some(place) = self.answers.iter().position(about) else {
                let stays = decision
                    .options
                    .iter()
                    .position(|option| *option == Choice::No);
                return stays.unwrap_or(0);
            };
            self.answers.remove(place)
        } else {
            self.answers.pop_front()
        };
        let Some(answer) = answer else {
            self.problems
                .push(format!("nothing answers {:?}", decision.asked));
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
            self.problems.push(format!(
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
    counters: Option<Vec<BTreeMap<String, u32>>>,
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
    counters: Option<BTreeMap<String, u32>>,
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
    counters: Option<BTreeMap<String, u32>>,
    /// The player who owns it, as of a designation the player holds.
    #[serde(default)]
    owner: Option<usize>,
    /// The room of a dungeon its venture marker is in.
    #[serde(default)]
    room: Option<u32>,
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
}

impl Act {
    /// The actions open to the player that are this one.
    fn among(&self, game: &Game) -> Vec<Choice> {
        let named = |id: &ObjectId, name: &Option<String>| {
            name.as_ref().is_some_and(|name| named(game, *id, name))
        };
        let fits = |action: &Choice| match action {
            Choice::Cast { card, .. } => named(card, &self.cast),
            Choice::Activate { source, .. } => named(source, &self.activate),
            Choice::PlayLand { card, .. } => named(card, &self.play),
            Choice::TurnFaceUp { card, .. } => {
                let printed = game.object(*card).map(|object| &object.printed.name);
                printed.is_some_and(|name| self.turn_face_up.as_ref() == Some(name))
            }
            _ => false,
        };
        game.actions(self.player).into_iter().filter(fits).collect()
    }
}

impl Scenario {
    pub fn read(json: &str) -> Result<Self, String> {
        serde_json::from_str(json).map_err(|error| error.to_string())
    }

    /// Run the scenario with a release's behaviours. Returns every way the game differed
    /// from what the scenario expects, as sentences; none when it passes.
    pub fn run(&self, library: &Library) -> Vec<String> {
        let mut problems = Vec::new();
        let mut game = match self.set_up(library) {
            Ok(game) => game,
            Err(problem) => return vec![problem],
        };
        for (number, step) in self.steps.iter().enumerate() {
            let found = take(&mut game, step);
            problems.extend(
                found
                    .into_iter()
                    .map(|problem| format!("step {}: {problem}", number + 1)),
            );
            if let Err(problem) = game.check() {
                problems.push(format!("step {}: {problem}", number + 1));
            }
        }
        problems
    }

    fn set_up(&self, library: &Library) -> Result<Game, String> {
        let stream = riffle_engine::rng::Stream::new(0, riffle_engine::rng::Use::Games, 0);
        let card = |name: &String| {
            library
                .named(name)
                .ok_or(format!("no behaviour is named {name}"))
        };
        // A game in which every player has a commander is a Commander game.
        let named: Vec<_> = self
            .setup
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
                    .map(|commander| (commander.clone(), Vec::new()))
                    .collect();
                new_commander_game(&decks, stream)
            }
            None => new_game(&vec![Vec::new(); self.setup.players.len()], stream),
        };
        let mut attachments = Vec::new();
        for (player, seat) in self.setup.players.iter().enumerate() {
            game.players[player].life = seat.life.unwrap_or(game.players[player].life);
            game.players[player].mana = Pool {
                mana: Mana::parse(&seat.mana)?,
                snow: Mana::default(),
            };
            game.players[player].counters = seat.counters.clone();
            for placed in &seat.battlefield {
                let (name, tapped, counters, host, damage, level) = match placed {
                    Placed::Name(name) => (name, false, BTreeMap::new(), &None, 0, 0),
                    Placed::With {
                        card,
                        tapped,
                        counters,
                        attached_to,
                        damage,
                        level,
                    } => (
                        card,
                        *tapped,
                        counters.clone(),
                        attached_to,
                        *damage,
                        *level,
                    ),
                };
                let id = game.add_card(player, card(name)?, Zone::Battlefield);
                let object = game.object_mut(id).expect("it was just added");
                (object.tapped, object.damage, object.level) = (tapped, damage, level);
                object.counters.extend(counters);
                attachments.extend(host.clone().map(|host| (id, host)));
            }
            if let Some(name) = seat.commander.as_ref().filter(|_| commanders.is_none()) {
                let id = game.add_card(player, card(name)?, Zone::Command);
                let number = game.object(id).and_then(|object| object.card);
                game.commanders.extend(number.map(|number| (number, 0)));
            }
            let zones = [
                (Zone::Hand, &seat.hand),
                (Zone::Graveyard, &seat.graveyard),
                (Zone::Exile, &seat.exile),
                (Zone::Sideboard, &seat.sideboard),
            ];
            for (zone, names) in zones {
                for name in names {
                    game.add_card(player, card(name)?, zone);
                }
            }
            for name in seat.library.iter().rev() {
                game.add_card(player, card(name)?, Zone::Library);
            }
        }
        for (id, host) in attachments {
            let found = game
                .battlefield
                .iter()
                .find(|other| game.name(**other).as_deref() == Some(&host));
            let host = *found.ok_or(format!(
                "{host} is not on the battlefield to be attached to"
            ))?;
            game.object_mut(id).expect("it was just added").attached_to = Some(host);
        }
        // Every permanent has been where it is since before its controller's turn began.
        let now = game.tick();
        for player in &mut game.players {
            player.turn_began = now;
        }
        (game.active, game.turn) = (self.setup.active, 1);
        game.range = self.setup.range;
        game.set_day(self.setup.time.day());
        game.step = step_named(&self.setup.step)?;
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

/// Take one step of a scenario and return what went wrong in it.
fn take(game: &mut Game, step: &Step) -> Vec<String> {
    let act = |game: &mut Game, about: Act, number: usize, answers: &[Answer], what: &str| {
        let Some(action) = about.among(game).into_iter().nth(number) else {
            return vec![format!("player {} may not {what} now", about.player)];
        };
        let mut script = Script::with(answers);
        let done = game.act(about.player, &action, &mut script);
        game.settle(&mut script);
        let undone = done
            .is_err()
            .then(|| format!("to {what} proved illegal and was undone"));
        undone.into_iter().chain(script.problems()).collect()
    };
    match step {
        Step::Cast {
            player,
            card,
            alternative,
            back,
            fused,
            choose,
        } => {
            let about = Act {
                player: *player,
                cast: Some(card.clone()),
                ..Act::default()
            };
            let way = |action: &Choice| matches!(action, Choice::Cast { alternative: with, back: face, fused: both, .. } if with == alternative && face == back && both == fused);
            match about.among(game).iter().position(way) {
                Some(number) => act(game, about, number, choose, &format!("cast {card}")),
                None => vec![format!("player {player} may not cast {card} that way now")],
            }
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
            act(game, about, *ability, choose, &format!("activate {card}"))
        }
        Step::Play { player, card, back } => {
            let about = Act {
                player: *player,
                play: Some(card.clone()),
                ..Act::default()
            };
            let face = |action: &Choice| matches!(action, Choice::PlayLand { back: face, .. } if face == back);
            match about.among(game).iter().position(face) {
                Some(number) => act(game, about, number, &[], &format!("play {card}")),
                None => vec![format!("player {player} may not play {card} that way now")],
            }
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
            match about.among(game).iter().position(way) {
                Some(number) => act(game, about, number, choose, &format!("turn {card} face up")),
                None => vec![format!(
                    "player {player} may not turn {card} face up that way now"
                )],
            }
        }
        Step::Resolve { times, choose } => {
            let mut script = Script::with(choose);
            for _ in 0..*times {
                game.settle(&mut script);
                game.resolve_top(&mut script);
                game.settle(&mut script);
            }
            script.problems()
        }
        Step::Begin { step, choose } => {
            let mut script = Script::with(choose);
            let step = match step_named(step) {
                Ok(step) => step,
                Err(problem) => return vec![problem],
            };
            if game.begin(step, &mut script) {
                turn_based(game, step, &mut script);
            }
            game.settle(&mut script);
            script.problems()
        }
        Step::EndCombat {} => {
            combat::end_combat(game);
            Vec::new()
        }
        Step::EndTurn { choose } => {
            let mut script = Script::with(choose);
            cleanup(game, &mut script);
            game.settle(&mut script);
            script.problems()
        }
        Step::Turn {
            player,
            until,
            choose,
        } => {
            let mut script = Script::with(choose);
            let until = match until.as_deref().map(step_named).transpose() {
                Ok(until) => until,
                Err(problem) => return vec![problem],
            };
            game.active = *player;
            turn_until(game, &mut script, false, until);
            game.settle(&mut script);
            script.problems()
        }
        Step::Turns { count, choose } => {
            let mut script = Script::with(choose);
            game.turn = 0;
            play(game, &mut script, *count);
            game.settle(&mut script);
            script.problems()
        }
        Step::Start { choose } => {
            let mut script = Script::with(choose);
            start(game, &mut script);
            script.problems()
        }
        Step::Expect(expect) => expect.check(game),
    }
}

impl Expect {
    /// Every way the game differs from what is expected.
    fn check(&self, game: &Game) -> Vec<String> {
        let mut problems = Vec::new();
        let mut differs = |what: String, expected: String, got: String| {
            if expected != got {
                problems.push(format!("expected {what} to be {expected}; it is {got}"));
            }
        };
        if let Some(life) = &self.life {
            let got: Vec<i32> = game.players.iter().map(|player| player.life).collect();
            differs(
                "the life totals".to_owned(),
                format!("{life:?}"),
                format!("{got:?}"),
            );
        }
        if let Some(pool) = &self.pool {
            let got: Vec<u32> = game
                .players
                .iter()
                .map(|player| player.mana.total())
                .collect();
            differs(
                "the mana in each pool".to_owned(),
                format!("{pool:?}"),
                format!("{got:?}"),
            );
        }
        let sizes = |zone: Zone| -> Vec<usize> {
            let seats = 0..game.players.len();
            seats.map(|seat| game.zone(zone, seat).len()).collect()
        };
        for (what, wanted, zone) in [
            ("the cards in each hand", &self.hand, Zone::Hand),
            ("the cards in each library", &self.library, Zone::Library),
            (
                "the cards in each graveyard",
                &self.graveyard,
                Zone::Graveyard,
            ),
        ] {
            if let Some(wanted) = wanted {
                differs(
                    what.to_owned(),
                    format!("{wanted:?}"),
                    format!("{:?}", sizes(zone)),
                );
            }
        }
        if let Some(counters) = &self.counters {
            let held = |held: &BTreeMap<String, u32>| -> BTreeMap<String, u32> {
                let some = held.iter().filter(|(_, count)| **count > 0);
                some.map(|(kind, count)| (kind.clone(), *count)).collect()
            };
            let got: Vec<_> = game
                .players
                .iter()
                .map(|player| held(&player.counters))
                .collect();
            differs(
                "the counters each player has".to_owned(),
                format!("{counters:?}"),
                format!("{got:?}"),
            );
        }
        if let Some(lost) = &self.lost {
            let got: Vec<bool> = game.players.iter().map(|player| player.lost).collect();
            differs(
                "who has lost".to_owned(),
                format!("{lost:?}"),
                format!("{got:?}"),
            );
        }
        if let Some(drawn) = self.drawn {
            differs(
                "whether the game is a draw".to_owned(),
                drawn.to_string(),
                game.drawn.to_string(),
            );
        }
        if let Some(winner) = self.winner {
            differs(
                "the player who has won".to_owned(),
                format!("{:?}", Some(winner)),
                format!("{:?}", game.winner()),
            );
        }
        if let Some(stack) = &self.stack {
            let got: Vec<String> = game
                .stack
                .iter()
                .rev()
                .filter_map(|id| game.name(*id))
                .collect();
            differs(
                "the stack, top first,".to_owned(),
                format!("{stack:?}"),
                format!("{got:?}"),
            );
        }
        for permanent in &self.battlefield {
            let fits = game
                .battlefield
                .iter()
                .filter(|id| permanent.fits(game, **id))
                .count();
            let wanted = permanent
                .count
                .map_or("one or more".to_owned(), |count| count.to_string());
            let enough = permanent.count.map_or(fits > 0, |count| count == fits);
            let got = if enough {
                wanted.clone()
            } else {
                format!("{fits}; on the battlefield: {}", describe(game))
            };
            differs(
                format!("the number of permanents like {permanent:?}"),
                wanted,
                got,
            );
        }
        for name in &self.absent {
            let there = game
                .battlefield
                .iter()
                .filter(|id| game.name(**id).as_deref() == Some(name))
                .count();
            differs(
                format!("the number of {name} on the battlefield"),
                "0".to_owned(),
                there.to_string(),
            );
        }
        if let Some(time) = self.time {
            differs(
                "the time of day".to_owned(),
                format!("{time:?}"),
                format!("{:?}", Time::of(game.day)),
            );
        }
        for held in &self.zones {
            let counted = |id: ObjectId| {
                let Some(object) = game.object(id) else {
                    return false;
                };
                let some = object.counters.iter().filter(|(_, count)| **count > 0);
                let has: BTreeMap<String, u32> =
                    some.map(|(kind, count)| (kind.clone(), *count)).collect();
                held.counters.as_ref().is_none_or(|wanted| *wanted == has)
                    && held.owner.is_none_or(|owner| owner == object.owner)
                    && held.room.is_none_or(|room| Some(room) == object.room)
            };
            let there = game
                .in_zone(held.zone)
                .any(|id| game.name(id).as_deref() == Some(&held.card) && counted(id));
            let expected = format!("in {:?}", held.zone);
            differs(
                held.card.clone(),
                expected.clone(),
                if there {
                    expected
                } else {
                    format!("in {:?}", zones_of(game, &held.card))
                },
            );
        }
        for name in &self.nowhere {
            differs(
                format!("the zones {name} is in"),
                "[]".to_owned(),
                format!("{:?}", zones_of(game, name)),
            );
        }
        for (acts, able) in [(&self.can, true), (&self.cannot, false)] {
            for act in acts {
                let open = !act.among(game).is_empty();
                differs(
                    format!("whether player {} may {act:?}", act.player),
                    able.to_string(),
                    open.to_string(),
                );
            }
        }
        let find = |name: &String| game.battlefield.iter().find(|id| named(game, **id, name));
        for (names, able) in [(&self.can_attack, true), (&self.cannot_attack, false)] {
            for name in names {
                let open = find(name).is_some_and(|id| combat::can_attack(game, *id));
                differs(
                    format!("whether {name} may attack"),
                    able.to_string(),
                    open.to_string(),
                );
            }
        }
        for (pairs, able) in [(&self.can_block, true), (&self.cannot_block, false)] {
            for pair in pairs {
                let open = find(&pair.creature).zip(find(&pair.blocks)).is_some_and(
                    |(blocker, attacker)| combat::can_block(game, *blocker, *attacker),
                );
                differs(
                    format!("whether {} may block {}", pair.creature, pair.blocks),
                    able.to_string(),
                    open.to_string(),
                );
            }
        }
        problems
    }
}

impl Permanent {
    fn fits(&self, game: &Game, id: ObjectId) -> bool {
        let (Some(object), Some(chars)) = (game.object(id), game.derived().objects.get(&id)) else {
            return false;
        };
        let same = |wanted: &Option<Vec<String>>, held: &std::collections::BTreeSet<String>| {
            wanted.as_ref().is_none_or(|wanted| {
                wanted
                    .iter()
                    .cloned()
                    .collect::<std::collections::BTreeSet<_>>()
                    == *held
            })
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
            && self.keywords.iter().all(|word| chars.has_keyword(word))
            && !self.not_keywords.iter().any(|word| chars.has_keyword(word))
            && self.damage.is_none_or(|damage| damage == object.damage)
            && self.attached_to.as_ref().is_none_or(|host| {
                let held = object.attached_to.and_then(|host| game.name(host));
                held.unwrap_or_default() == *host
            })
            && self
                .attacking
                .is_none_or(|attacking| attacking == object.attacking.is_some())
            && self
                .blocking
                .is_none_or(|blocking| blocking != object.blocking.is_empty())
            && self.token.is_none_or(|token| token == object.token)
            && self.counters.as_ref().is_none_or(|counters| {
                let held: BTreeMap<_, _> = object
                    .counters
                    .iter()
                    .filter(|(_, count)| **count > 0)
                    .collect();
                counters.iter().collect::<BTreeMap<_, _>>() == held
            })
    }
}

/// The zones of every object with the name.
fn zones_of(game: &Game, name: &str) -> Vec<Zone> {
    let named = game.objects().filter(|object| object.copiable.name == name);
    named.map(|object| object.zone).collect()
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
    game.battlefield
        .iter()
        .filter_map(one)
        .collect::<Vec<_>>()
        .join("; ")
}
