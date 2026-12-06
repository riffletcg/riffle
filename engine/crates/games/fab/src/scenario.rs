//! Scenarios: a game of Flesh and Blood set up by hand, steps taken in it, and the state
//! the rules say must follow. Cards are named by their item ids, since the cards of a
//! pitch triplet share a name.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use riffle_engine::language::Behaviour;
use riffle_engine::library::Library;
use riffle_engine::mana::Mana;
use riffle_engine::rng::{Stream, Use};
use riffle_engine::{Asked, Choice, Chooser, Decision, Game, ObjectId, Target, Zone};
use serde::Deserialize;

use crate::{PHASES, RULES, combat, end_phase, equipped, start, turn};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub name: String,
    /// The numbers of the comprehensive rules the scenario shows.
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
    /// The hero's life, when it is not the hero's printed life.
    life: Option<i32>,
    /// The action points; one for the turn-player in the action phase unless said.
    actions: Option<u32>,
    /// The resource points.
    resources: u32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Step {
    /// Play a card from hand or arsenal.
    Play {
        player: usize,
        card: String,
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
        #[serde(default = "once")]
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
}

fn once() -> u32 {
    1
}

/// An answer to a question the rules put, given in the order the questions come. A
/// question no answer is given for takes its first option.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Answer {
    Pitch(String),
    Defend(String),
    /// `player N` or a card.
    Target(String),
    Arsenal(String),
    Bottom(String),
    /// What an attack attacks: `player N`.
    Attack(String),
    /// The option `Yes`, wherever it is offered.
    Yes {},
    /// The option `No`, wherever it is offered.
    No {},
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Expect {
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
    counters: Option<BTreeMap<String, u32>>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Action {
    player: usize,
    #[serde(default)]
    play: Option<String>,
    #[serde(default)]
    activate: Option<String>,
}

/// The cards a scenario names, by item id.
struct Cards<'a>(&'a Library);

impl Cards<'_> {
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

/// Answers questions from a scenario's list, each when its question comes.
struct Scripted<'a> {
    cards: &'a Cards<'a>,
    answers: VecDeque<Answer>,
}

impl Chooser for Scripted<'_> {
    fn choose(&mut self, game: &Game, decision: &Decision) -> usize {
        let Some(answer) = self.answers.front() else {
            return 0;
        };
        let object = |item: &str| {
            decision.options.iter().position(
                |option| matches!(option, Choice::Object(id) if self.cards.is(game, *id, item)),
            )
        };
        let place = match (answer, &decision.asked) {
            (Answer::Pitch(item), Asked::Pitch)
            | (Answer::Defend(item), Asked::Defend(_))
            | (Answer::Arsenal(item), Asked::Arsenal)
            | (Answer::Bottom(item), Asked::Bottom) => object(item),
            (Answer::Target(named), Asked::Target { .. })
            | (Answer::Attack(named), Asked::Attack(_)) => {
                decision.options.iter().position(|option| match option {
                    Choice::Target(Target::Player(player)) => *named == format!("player {player}"),
                    Choice::Target(Target::Object(id)) => self.cards.is(game, *id, named),
                    _ => false,
                })
            }
            (Answer::Yes {}, _) => decision
                .options
                .iter()
                .position(|option| *option == Choice::Yes),
            (Answer::No {}, _) => decision
                .options
                .iter()
                .position(|option| *option == Choice::No),
            _ => None,
        };
        if place.is_some() {
            self.answers.pop_front();
        }
        place.unwrap_or(0)
    }
}

impl Scenario {
    pub fn read(json: &str) -> Result<Self, String> {
        serde_json::from_str(json).map_err(|error| error.to_string())
    }

    /// Every item the scenario names.
    pub fn names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for seat in &self.setup.players {
            names.push(seat.hero.clone());
            for list in [
                &seat.arena,
                &seat.hand,
                &seat.deck,
                &seat.arsenal,
                &seat.graveyard,
                &seat.pitch,
            ] {
                names.extend(list.iter().cloned());
            }
        }
        names.sort();
        names.dedup();
        names
    }

    /// Play the scenario out with the behaviours of a release, and say what went wrong.
    pub fn run(&self, library: &Library) -> Result<(), String> {
        let cards = Cards(library);
        let mut game = self.set_up(&cards)?;
        for (number, step) in self.steps.iter().enumerate() {
            let at = |problem: String| format!("step {}: {problem}", number + 1);
            take(&mut game, &cards, step).map_err(at)?;
            game.check().map_err(at)?;
        }
        Ok(())
    }

    fn set_up(&self, cards: &Cards) -> Result<Game, String> {
        let setup = &self.setup;
        let stream = Stream::new(0, Use::Games, 0);
        let mut game = Game::new(&RULES, setup.players.len(), 0, stream);
        game.active = setup.active;
        game.turn = 1;
        game.step = PHASES
            .iter()
            .chain(&combat::STEPS)
            .find(|step| **step == setup.step)
            .ok_or(format!("no step is named {}", setup.step))?;
        for (player, seat) in setup.players.iter().enumerate() {
            let hero = cards.get(&seat.hero)?;
            let printed = i32::try_from(hero.life.unwrap_or(0)).unwrap_or(i32::MAX);
            game.players[player].life = seat.life.unwrap_or(printed);
            game.add_card(player, hero, Zone::Battlefield);
            let arena: Result<Vec<_>, String> =
                seat.arena.iter().map(|item| cards.get(item)).collect();
            for card in equipped(&arena?) {
                game.add_card(player, card, Zone::Battlefield);
            }
            let zones = [
                (&seat.hand, Zone::Hand),
                (&seat.arsenal, Zone::Arsenal),
                (&seat.graveyard, Zone::Graveyard),
                (&seat.pitch, Zone::Pitch),
            ];
            for (listed, zone) in zones {
                for item in listed {
                    game.add_card(player, cards.get(item)?, zone);
                }
            }
            for item in seat.deck.iter().rev() {
                game.add_card(player, cards.get(item)?, Zone::Library);
            }
            let acting = player == setup.active && setup.step == "action";
            game.players[player].actions = seat.actions.unwrap_or(u32::from(acting));
            game.players[player]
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

fn take(game: &mut Game, cards: &Cards, step: &Step) -> Result<(), String> {
    let script = |answers: &[Answer]| Scripted {
        cards,
        answers: answers.iter().cloned().collect(),
    };
    let used = |chooser: Scripted| match chooser.answers.front() {
        Some(answer) => Err(format!("{answer:?} was not asked for")),
        None => Ok(()),
    };
    match step {
        Step::Play {
            player,
            card,
            choose,
        } => {
            let id = find(game, cards, *player, card, &[Zone::Hand, Zone::Arsenal]).ok_or(
                format!("{card} is not in the hand or arsenal of player {player}"),
            )?;
            let wanted = Choice::Cast {
                card: id,
                alternative: None,
                back: false,
                fused: false,
            };
            if !game.actions(*player).contains(&wanted) {
                return Err(format!("player {player} cannot play {card}"));
            }
            let mut chooser = script(choose);
            game.act(*player, &wanted, &mut chooser)
                .map_err(|_| format!("playing {card} was undone"))?;
            game.settle(&mut chooser);
            used(chooser)
        }
        Step::Activate {
            player,
            card,
            choose,
        } => {
            let id = find(game, cards, *player, card, &[Zone::Battlefield])
                .ok_or(format!("{card} is not in the arena"))?;
            let wanted = game
                .actions(*player)
                .into_iter()
                .find(|option| matches!(option, Choice::Activate { source, .. } if *source == id))
                .ok_or(format!("player {player} cannot activate {card}"))?;
            let mut chooser = script(choose);
            game.act(*player, &wanted, &mut chooser)
                .map_err(|_| format!("activating {card} was undone"))?;
            game.settle(&mut chooser);
            used(chooser)
        }
        Step::Pass { times, choose } => {
            let mut chooser = script(choose);
            for _ in 0..*times {
                pass(game, &mut chooser)?;
            }
            used(chooser)
        }
        Step::EndTurn { choose } => {
            let mut chooser = script(choose);
            while game.step != "action" || !game.chain.is_empty() || !game.stack.is_empty() {
                pass(game, &mut chooser)?;
            }
            end_phase(game, &mut chooser);
            game.active = game.next_player(game.active);
            used(chooser)
        }
        Step::Start { choose } => {
            let mut chooser = script(choose);
            start(game, &mut chooser);
            used(chooser)
        }
        Step::Turns { count, choose } => {
            let mut chooser = script(choose);
            for _ in 0..*count {
                if !game.over() {
                    turn(game, &mut chooser);
                    game.active = game.next_player(game.active);
                }
            }
            used(chooser)
        }
        Step::Expect(expect) => check(game, cards, expect),
    }
}

/// Every player passes in a row once.
fn pass(game: &mut Game, chooser: &mut dyn Chooser) -> Result<(), String> {
    if game.over() {
        return Err("the game is over".to_owned());
    }
    if game.stack.is_empty() {
        if !combat::advance(game, chooser) {
            return Err("the action phase would end: take the end of the turn".to_owned());
        }
    } else if !(game.rules.resolve)(game, chooser) {
        combat::advance(game, chooser);
    }
    game.settle(chooser);
    Ok(())
}

fn zone_name(zone: Zone) -> &'static str {
    match zone {
        Zone::Library => "deck",
        Zone::Hand => "hand",
        Zone::Battlefield => "arena",
        Zone::Graveyard => "graveyard",
        Zone::Stack => "stack",
        Zone::Exile => "banished",
        Zone::Command => "command",
        Zone::Pitch => "pitch",
        Zone::Arsenal => "arsenal",
        Zone::Sideboard => "inventory",
    }
}

fn counts(game: &Game, zone: impl Fn(&riffle_engine::Player) -> usize) -> Vec<usize> {
    game.players.iter().map(zone).collect()
}

fn check(game: &Game, cards: &Cards, expect: &Expect) -> Result<(), String> {
    let mut wrong = Vec::new();
    let mut compare = |what: &str, got: String, wanted: Option<String>| {
        if let Some(wanted) = wanted
            && got != wanted
        {
            wrong.push(format!("{what} is {got}, not {wanted}"));
        }
    };
    let shown = |value: &dyn std::fmt::Debug| format!("{value:?}");
    let life: Vec<i32> = game.players.iter().map(|player| player.life).collect();
    compare("life", shown(&life), expect.life.as_ref().map(|v| shown(v)));
    let zones = [
        (
            "hand",
            &expect.hand,
            counts(game, |player| player.hand.len()),
        ),
        (
            "deck",
            &expect.deck,
            counts(game, |player| player.library.len()),
        ),
        (
            "graveyard",
            &expect.graveyard,
            counts(game, |player| player.graveyard.len()),
        ),
        (
            "pitch",
            &expect.pitch,
            counts(game, |player| player.pitch.len()),
        ),
        (
            "arsenal",
            &expect.arsenal,
            counts(game, |player| player.arsenal.len()),
        ),
    ];
    let arena = (0..game.players.len()).map(|player| crate::rules::controlled(game, player).len());
    let zones = zones
        .into_iter()
        .chain([("arena", &expect.arena, arena.collect())]);
    for (name, wanted, got) in zones {
        compare(name, shown(&got), wanted.as_ref().map(|v| shown(v)));
    }
    let actions: Vec<u32> = game.players.iter().map(|player| player.actions).collect();
    compare(
        "actions",
        shown(&actions),
        expect.actions.as_ref().map(|v| shown(v)),
    );
    let resources: Vec<u32> = game
        .players
        .iter()
        .map(|player| player.mana.total())
        .collect();
    compare(
        "resources",
        shown(&resources),
        expect.resources.as_ref().map(|v| shown(v)),
    );
    let named = |ids: &[ObjectId]| -> Vec<String> {
        ids.iter()
            .filter_map(|id| cards.item(game, *id).or_else(|| game.name(*id)))
            .collect()
    };
    let chain: Vec<ObjectId> = game
        .chain
        .iter()
        .copied()
        .filter(|id| game.object(*id).is_some())
        .collect();
    compare(
        "the chain",
        shown(&named(&chain)),
        expect.chain.as_ref().map(|v| shown(v)),
    );
    let defending = combat::attack(game).map(|attack| combat::defending(game, attack));
    let defending = named(&defending.unwrap_or_default());
    compare(
        "defending",
        shown(&defending),
        expect.defending.as_ref().map(|v| shown(v)),
    );
    compare(
        "the stack",
        shown(&named(&game.stack)),
        expect.stack.as_ref().map(|v| shown(v)),
    );
    compare("the step", game.step.to_owned(), expect.step.clone());
    let lost: Vec<usize> = (0..game.players.len())
        .filter(|seat| game.players[*seat].lost)
        .collect();
    compare(
        "who lost",
        shown(&lost),
        expect.lost.as_ref().map(|v| shown(v)),
    );
    compare(
        "drawn",
        game.drawn.to_string(),
        expect.drawn.map(|drawn| drawn.to_string()),
    );
    for placed in &expect.zones {
        let found = game
            .objects()
            .filter(|object| cards.is(game, object.id, &placed.card))
            .any(|object| {
                let held = object.counters.iter().filter(|(_, count)| **count > 0);
                let held: BTreeMap<String, u32> =
                    held.map(|(kind, count)| (kind.clone(), *count)).collect();
                zone_name(object.zone) == placed.zone
                    && placed
                        .counters
                        .as_ref()
                        .is_none_or(|wanted| *wanted == held)
            });
        if !found {
            let with = placed
                .counters
                .as_ref()
                .map(|counters| format!(" with counters {counters:?}"));
            wrong.push(format!(
                "{} is not in the {}{}",
                placed.card,
                placed.zone,
                with.unwrap_or_default()
            ));
        }
    }
    for (action, allowed) in expect
        .can
        .iter()
        .map(|action| (action, true))
        .chain(expect.cannot.iter().map(|action| (action, false)))
    {
        let offered = game
            .actions(action.player)
            .iter()
            .any(|option| match option {
                Choice::Cast { card, .. } => action
                    .play
                    .as_ref()
                    .is_some_and(|item| cards.is(game, *card, item)),
                Choice::Activate { source, .. } => action
                    .activate
                    .as_ref()
                    .is_some_and(|item| cards.is(game, *source, item)),
                _ => false,
            });
        if offered != allowed {
            let what = action.play.as_ref().or(action.activate.as_ref());
            let can = if allowed { "cannot" } else { "can" };
            wrong.push(format!(
                "player {} {can} play {}",
                action.player,
                what.map_or("", String::as_str)
            ));
        }
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(wrong.join("; "))
    }
}
