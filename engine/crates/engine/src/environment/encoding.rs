//! A seat's view of a game as whole numbers of a fixed length, for a learner, with a mask
//! of the options it may choose: one encoding to a game, kept as a versioned contract at
//! `engine/contracts/observation/<game>.json`.
//!
//! An observation is made from what the seat sees ([`Game::view`]) and the decision put to
//! it, and from nothing else but whether each player has left the game, which every seat
//! sees. It is four tables of whole numbers, one after another, each read row by row:
//!
//! - `table`, one row: the game as a whole and the decision asked;
//! - `players`, a row to each of [`MOST_SEATS`] seats, the observing seat's first and the
//!   rest in turn order after it, so a learner plays any seat alike;
//! - `objects`, a row to each place the encoding keeps for the objects of a zone: each
//!   player's hand, graveyard, pitch, and arsenal, in the players' order, then the
//!   battlefield, the stack, and exile;
//! - `options`, a row to each action: the option at that place in the decision asked.
//!
//! Seats are numbered from the observing seat, which is 0. An object is named by a hash
//! of its name ([`name`]), so no list of every card is needed. A zone holding more objects
//! than it has places shows its last ones; its count in the player's row counts them all.
//! A decision with more options than there are actions offers its first ones.

use std::collections::BTreeMap;

use serde::Serialize;
#[cfg(feature = "schema")]
use serde_json::{Value, json};

use super::MOST_SEATS;
use crate::Zone;
use crate::choice::{Asked, Choice, Decision};
use crate::state::{Game, ObjectId, PlayerId, Target};
use crate::view::Seen;

/// The places an encoding keeps for each zone's objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Places {
    /// Each player's zones.
    pub hand: usize,
    pub graveyard: usize,
    pub pitch: usize,
    pub arsenal: usize,
    /// The zones the players share.
    pub battlefield: usize,
    pub stack: usize,
    pub exile: usize,
}

impl Places {
    /// Each player's zones with their places, in the encoding's order.
    fn owned(self) -> [(Zone, usize); 4] {
        [
            (Zone::HAND, self.hand),
            (Zone::GRAVEYARD, self.graveyard),
            (crate::zone!("pitch"), self.pitch),
            (crate::zone!("arsenal"), self.arsenal),
        ]
    }

    /// The zones the players share with their places, in the encoding's order.
    fn shared(self) -> [(Zone, usize); 3] {
        [
            (Zone::BATTLEFIELD, self.battlefield),
            (Zone::STACK, self.stack),
            (Zone::EXILE, self.exile),
        ]
    }
}

/// How one game's observations are encoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Encoding {
    /// The game's code.
    pub game: &'static str,
    /// The version of the encoding, under the contracts' compatibility rules: a number
    /// whose meaning changes is a new major version.
    pub version: &'static str,
    /// The game's steps and phases, as a view names them, in the lists the game keeps
    /// them in; the encoding numbers them in this order.
    pub steps: &'static [&'static [&'static str]],
    pub places: Places,
    /// The options a decision is encoded with: the size of the action space.
    pub actions: usize,
}

/// A seat's observation: the encoding's numbers, and a 1 for each action the seat may
/// take now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Observed {
    pub observation: Vec<i32>,
    pub action_mask: Vec<u8>,
}

/// How one game's observations are encoded for a learner: what a seat sees, as whole numbers
/// of a fixed length, and a mask of the actions it may take. An observation is the tables
/// below one after another, each read row by row, every row holding one whole number for
/// each of the table's columns. Seats are numbered from the observing seat, which is 0, in
/// turn order. Each game's file, `engine/contracts/observation/<game>.json`, is written
/// from the engine's code, and the runner's tests keep the two equal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(deny_unknown_fields))]
pub struct Contract {
    /// The schema the file is written by.
    #[serde(rename = "$schema")]
    pub schema: &'static str,
    /// The game whose observations this encodes.
    pub game: &'static str,
    /// The encoding's version, under the contracts' compatibility rules: a number whose
    /// meaning changes is a new major version.
    #[cfg_attr(feature = "schema", schemars(regex(pattern = SEMVER)))]
    pub version: &'static str,
    /// The seats the players table has a row for, the most a game is played with.
    #[cfg_attr(feature = "schema", schemars(range(min = 1)))]
    pub seats: usize,
    /// The whole numbers in an observation: each table's rows times its columns, added up.
    #[cfg_attr(feature = "schema", schemars(range(min = 1)))]
    pub length: usize,
    /// The actions, and so the length of the mask: the option at each place of the
    /// decision asked. A decision with more options offers its first ones.
    #[cfg_attr(feature = "schema", schemars(range(min = 1)))]
    pub actions: usize,
    /// The game's steps and phases, numbered from 0 in this order; -1 is a step not listed.
    pub steps: Names,
    /// What a decision can be about, numbered from 0 in this order.
    pub asked: Names,
    /// The kinds of option, numbered from 0 in this order.
    pub choices: Names,
    /// The value each flag adds to an option's flags.
    #[cfg_attr(
        feature = "schema",
        schemars(extend("additionalProperties" = {"type": "integer", "minimum": 1}))
    )]
    pub flags: BTreeMap<&'static str, i32>,
    /// The tables, in the order an observation holds them: the game as a whole and the
    /// decision asked; a row to each seat; a row to each place kept for an object, zone by
    /// zone; and a row to each action.
    #[cfg_attr(feature = "schema", schemars(transform = in_order))]
    pub tables: Vec<Layout>,
}

/// A version as the contracts write one: major, minor, and patch.
#[cfg(feature = "schema")]
const SEMVER: &str = r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$";

/// The tables of an observation, in their order.
const TABLES: [&str; 4] = ["table", "players", "objects", "options"];

/// Names, each numbered by its place from 0.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(extend("uniqueItems" = true)))]
pub struct Names(
    #[cfg_attr(feature = "schema", schemars(inner(length(min = 1))))] pub Vec<&'static str>,
);

/// One table of an observation: its rows, and the columns each row holds a number for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(deny_unknown_fields))]
pub struct Layout {
    #[cfg_attr(feature = "schema", schemars(length(min = 1)))]
    pub name: &'static str,
    #[cfg_attr(feature = "schema", schemars(range(min = 1)))]
    pub rows: usize,
    /// The places kept for each zone's objects, in the order the rows hold them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zones: Option<Vec<Placed>>,
    #[cfg_attr(feature = "schema", schemars(length(min = 1)))]
    pub columns: Vec<Column>,
}

/// The places kept for one zone's objects.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(deny_unknown_fields))]
pub struct Placed {
    pub zone: Zone,
    /// The seat whose zone it is; a zone the players share has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seat: Option<usize>,
    pub rows: usize,
}

/// A column of a table, by its name and what it holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(deny_unknown_fields))]
pub struct Column {
    #[cfg_attr(feature = "schema", schemars(length(min = 1)))]
    pub name: &'static str,
    #[cfg_attr(feature = "schema", schemars(length(min = 1)))]
    pub about: &'static str,
}

/// A table's columns, each by its name and what it holds.
type Columns = [(&'static str, &'static str)];

const TABLE: &Columns = &[
    ("seats", "The seats at the table."),
    ("turn", "The game's turn, counting every player's."),
    ("active", "The seat whose turn it is."),
    (
        "step",
        "The step or phase, by its place in `steps`; -1 for one not listed.",
    ),
    (
        "asked",
        "What the seat is asked, by its place in `asked`; -1 when it is not asked.",
    ),
    (
        "about",
        "The row in `objects` of the object the decision is about; -1 for none.",
    ),
    (
        "options",
        "The options the decision offers, all of them, even past the actions.",
    ),
    ("over", "1 when the game is over."),
];

const PLAYER: &Columns = &[
    ("present", "1 for a seat at the table."),
    ("life", "The player's life."),
    ("library", "The cards in the library."),
    ("hand", "The cards in hand."),
    ("graveyard", "The cards in the graveyard."),
    ("arsenal", "The cards in the arsenal."),
    ("actions", "The action points, in a game that counts them."),
    ("lost", "1 when the player has left the game."),
];

const OBJECT: &Columns = &[
    ("present", "1 for a place an object fills."),
    (
        "name",
        "The hash of the object's name; 0 when the seat cannot see what it is.",
    ),
    ("controller", "The seat that controls it."),
    ("tapped", "1 when it is tapped."),
    (
        "power",
        "Its power; 0 when it has none or the seat cannot see it.",
    ),
    (
        "toughness",
        "Its toughness; 0 when it has none or the seat cannot see it.",
    ),
];

const OPTION: &Columns = &[
    (
        "present",
        "1 for an action the decision offers, as the mask says.",
    ),
    ("choice", "The kind of option, by its place in `choices`."),
    (
        "object",
        "The row in `objects` of the object it is about; -1 for none or one out of view.",
    ),
    (
        "name",
        "The hash of the name of the object it is about; 0 for none.",
    ),
    (
        "number",
        "A number it carries: a value, an ability's or a mana kind's place, or a pool's item; -1 for none.",
    ),
    ("player", "The seat it targets; -1 for none."),
    (
        "flags",
        "The sum of the `flags` that hold: the card's other face, an alternative cost, both halves, or its mana cost.",
    ),
];

/// What a decision can be about, in the order the encoding numbers them, as JSON names
/// them.
pub const ASKED: [&str; 29] = [
    "priority",
    "target",
    "cost",
    "replacement",
    "copy",
    "sacrifice",
    "give",
    "x",
    "way",
    "mode",
    "order",
    "spend",
    "may",
    "scry",
    "surveil",
    "search",
    "choose",
    "mana",
    "pitch",
    "defend",
    "arsenal",
    "colour",
    "mulligan",
    "bottom",
    "attack",
    "block",
    "assign",
    "discard",
    "pick",
];

/// The kinds of option, in the order the encoding numbers them, as JSON names them.
pub const CHOICES: [&str; 15] = [
    "pass",
    "play_land",
    "cast",
    "activate",
    "turn_face_up",
    "target",
    "object",
    "yes",
    "no",
    "pay_automatically",
    "mana",
    "keep",
    "mulligan",
    "number",
    "item",
];

/// The flags an option row's `flags` adds up.
const FLAGS: [(&str, i32); 4] = [
    ("back", 1),
    ("alternative", 2),
    ("fused", 4),
    ("mana_cost", 8),
];

/// An object's name as a whole number: the 32-bit FNV-1a hash of its UTF-8 bytes, read as
/// signed, and 0 for no name.
pub fn name(name: &str) -> i32 {
    if name.is_empty() {
        return 0;
    }
    let hash = (name.bytes()).fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    i32::from_ne_bytes(hash.to_ne_bytes())
}

/// A decision's kind by its place in [`ASKED`], and the object it is about.
fn asked(asked: &Asked) -> (usize, Option<ObjectId>) {
    match asked {
        Asked::Priority => (0, None),
        Asked::Target { of, .. } => (1, Some(*of)),
        Asked::Cost(_) => (2, None),
        Asked::Replacement => (3, None),
        Asked::Copy => (4, None),
        Asked::Sacrifice => (5, None),
        Asked::Give(_) => (6, None),
        Asked::X => (7, None),
        Asked::Way => (8, None),
        Asked::Mode => (9, None),
        Asked::Order => (10, None),
        Asked::Spend => (11, None),
        Asked::May => (12, None),
        Asked::Scry(card) => (13, Some(*card)),
        Asked::Surveil(card) => (14, Some(*card)),
        Asked::Search => (15, None),
        Asked::Choose => (16, None),
        Asked::Mana => (17, None),
        Asked::Pitch => (18, None),
        Asked::Defend(attack) => (19, Some(*attack)),
        Asked::Arsenal => (20, None),
        Asked::Colour => (21, None),
        Asked::Mulligan => (22, None),
        Asked::Bottom => (23, None),
        Asked::Attack(creature) => (24, Some(*creature)),
        Asked::Block(creature) => (25, Some(*creature)),
        Asked::Assign { from, .. } => (26, Some(*from)),
        Asked::Discard => (27, None),
        Asked::Pick { .. } => (28, None),
    }
}

/// What an option row says of an option, before the object it names is placed: its kind
/// by its place in [`CHOICES`], the object, the number, the player targeted, and the flags.
fn choice(choice: &Choice) -> (usize, Option<ObjectId>, i32, Option<PlayerId>, i32) {
    let flag = |set: bool, named: &str| {
        let value = FLAGS.iter().find(|(name, _)| *name == named);
        value.map_or(0, |(_, value)| i32::from(set) * value)
    };
    let number = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
    match choice {
        Choice::Pass => (0, None, -1, None, 0),
        Choice::PlayLand { card, back } => (1, Some(*card), -1, None, flag(*back, "back")),
        Choice::Cast {
            card,
            alternative,
            back,
            fused,
        } => {
            let flags = flag(*back, "back")
                + flag(alternative.is_some(), "alternative")
                + flag(*fused, "fused");
            (2, Some(*card), -1, None, flags)
        }
        Choice::Activate { source, ability } => {
            let place = i32::try_from(*ability).unwrap_or(i32::MAX);
            (3, Some(*source), place, None, 0)
        }
        Choice::TurnFaceUp { card, mana_cost } => {
            (4, Some(*card), -1, None, flag(*mana_cost, "mana_cost"))
        }
        Choice::Target(Target::Object(id)) => (5, Some(*id), -1, None, 0),
        Choice::Target(Target::Player(player)) => (5, None, -1, Some(*player), 0),
        Choice::Object(id) => (6, Some(*id), -1, None, 0),
        Choice::Yes => (7, None, -1, None, 0),
        Choice::No => (8, None, -1, None, 0),
        Choice::PayAutomatically => (9, None, -1, None, 0),
        Choice::Mana(kind) => (10, None, i32::try_from(*kind).unwrap_or(i32::MAX), None, 0),
        Choice::Keep => (11, None, -1, None, 0),
        Choice::Mulligan => (12, None, -1, None, 0),
        Choice::Number(value) => (13, None, number(*value), None, 0),
        Choice::Item(item) => (14, None, number(*item), None, 0),
    }
}

/// The objects table as it is filled: its rows, and the row of each object placed.
struct Objects {
    rows: Vec<i32>,
    placed: BTreeMap<ObjectId, usize>,
}

impl Objects {
    /// Fill a zone's places with its last objects, leaving the rest of them empty.
    fn zone(&mut self, seen: &[Seen], places: usize, seat: impl Fn(PlayerId) -> i32) {
        let first = self.rows.len() / OBJECT.len();
        let shown = &seen[seen.len().saturating_sub(places)..];
        for (row, object) in (first..).zip(shown) {
            self.placed.insert(object.id, row);
            self.rows.extend([
                1,
                name(&object.name),
                seat(object.controller),
                i32::from(object.tapped),
                object.power.unwrap_or(0),
                object.toughness.unwrap_or(0),
            ]);
        }
        let empty = (places - shown.len()) * OBJECT.len();
        self.rows.extend(std::iter::repeat_n(0, empty));
    }

    /// The row of an object placed, or -1.
    fn row(&self, id: Option<ObjectId>) -> i32 {
        let row = id.and_then(|id| self.placed.get(&id));
        row.map_or(-1, |row| i32::try_from(*row).unwrap_or(i32::MAX))
    }
}

/// The objects of a zone a seat may not see or that is not at the table: none.
fn zone(seen: Option<&Vec<Seen>>) -> &[Seen] {
    seen.map_or(&[], Vec::as_slice)
}

/// A count as a whole number of the observation.
fn count(count: impl TryInto<i32>) -> i32 {
    count.try_into().unwrap_or(i32::MAX)
}

impl Encoding {
    /// The steps, in the order the encoding numbers them.
    fn steps(&self) -> impl Iterator<Item = &'static str> {
        self.steps.iter().flat_map(|steps| steps.iter().copied())
    }

    /// The places for objects, all zones together.
    fn objects(&self) -> usize {
        let rows = |zones: &[(Zone, usize)]| zones.iter().map(|(_, rows)| rows).sum::<usize>();
        MOST_SEATS * rows(&self.places.owned()) + rows(&self.places.shared())
    }

    /// The length of an observation.
    pub fn length(&self) -> usize {
        TABLE.len()
            + MOST_SEATS * PLAYER.len()
            + self.objects() * OBJECT.len()
            + self.actions * OPTION.len()
    }

    /// What a seat observes of a game, with the decision put to a seat, if any: the seat's
    /// options are shown and its mask set only when the decision is the seat's.
    pub fn observe(&self, game: &Game, seat: PlayerId, decision: Option<&Decision>) -> Observed {
        let view = game.view(seat);
        let seats = game.players().len();
        let relative = |player: PlayerId| count((player + seats - seat) % seats);
        let at = |place: usize| (place < seats).then(|| &view.players[(seat + place) % seats]);
        let places = self.places;
        let mut objects = Objects {
            rows: Vec::with_capacity(self.objects() * OBJECT.len()),
            placed: BTreeMap::new(),
        };
        for place in 0..MOST_SEATS {
            for (owned, rows) in places.owned() {
                let cards = at(place).and_then(|player| player.cards(owned));
                objects.zone(zone(cards), rows, relative);
            }
        }
        for (shared, rows) in places.shared() {
            let cards = view.zone(shared).and_then(|seen| seen.cards.as_ref());
            objects.zone(zone(cards), rows, relative);
        }

        let mut observation = Vec::with_capacity(self.length());
        let asked = decision.filter(|decision| decision.player == seat);
        let (kind, about) = asked.map_or((-1, None), |decision| {
            let (kind, about) = self::asked(&decision.asked);
            (count(kind), about)
        });
        let step = self.steps().position(|step| step == view.step);
        observation.extend([
            count(seats),
            count(view.turn),
            relative(view.active),
            step.map_or(-1, count),
            kind,
            objects.row(about),
            asked.map_or(0, |decision| count(decision.options.len())),
            i32::from(game.over()),
        ]);
        for place in 0..MOST_SEATS {
            let row = at(place).map_or([0; 8], |player| {
                let lost = game.player((seat + place) % seats).lost;
                [
                    1,
                    player.life,
                    count(player.count(Zone::LIBRARY)),
                    count(player.count(Zone::HAND)),
                    count(player.count(Zone::GRAVEYARD)),
                    count(player.count(crate::zone!("arsenal"))),
                    count(player.actions),
                    i32::from(lost),
                ]
            });
            observation.extend(row);
        }
        observation.extend(&objects.rows);

        let offered = asked.map_or(&[][..], |decision| &decision.options[..]);
        let offered = &offered[..offered.len().min(self.actions)];
        let look = game.look();
        for option in offered {
            let (kind, object, number, player, flags) = choice(option);
            let named = object.and_then(|id| Some(name(&look.of(id)?.name)));
            observation.extend([
                1,
                count(kind),
                objects.row(object),
                named.unwrap_or(0),
                number,
                player.map_or(-1, relative),
                flags,
            ]);
        }
        let empty = (self.actions - offered.len()) * OPTION.len();
        observation.extend(std::iter::repeat_n(0, empty));
        let mut action_mask = vec![0; self.actions];
        action_mask[..offered.len()].fill(1);
        Observed {
            observation,
            action_mask,
        }
    }

    /// The encoding as its contract states it.
    pub fn contract(&self) -> Contract {
        let columns = |columns: &Columns| {
            let column = |(name, about): &(&'static str, &'static str)| Column { name, about };
            columns.iter().map(column).collect()
        };
        let places = self.places;
        let mut zones = Vec::new();
        for seat in 0..MOST_SEATS {
            zones.extend((places.owned()).map(|(zone, rows)| Placed {
                zone,
                seat: Some(seat),
                rows,
            }));
        }
        zones.extend((places.shared()).map(|(zone, rows)| Placed {
            zone,
            seat: None,
            rows,
        }));
        let [table, players, objects, options] = TABLES;
        let layout = |name, rows, zones, laid: &Columns| Layout {
            name,
            rows,
            zones,
            columns: columns(laid),
        };
        Contract {
            schema: "./observation.schema.json",
            game: self.game,
            version: self.version,
            seats: MOST_SEATS,
            length: self.length(),
            actions: self.actions,
            steps: Names(self.steps().collect()),
            asked: Names(ASKED.to_vec()),
            choices: Names(CHOICES.to_vec()),
            flags: FLAGS.into_iter().collect(),
            tables: vec![
                layout(table, 1, None, TABLE),
                layout(players, MOST_SEATS, None, PLAYER),
                layout(objects, self.objects(), Some(zones), OBJECT),
                layout(options, self.actions, None, OPTION),
            ],
        }
    }
}

/// The observation contract's JSON Schema, as `engine/contracts/observation/observation.schema.json`
/// holds it: written from [`Contract`], a game's code being one of `games`.
#[cfg(feature = "schema")]
pub fn schema(games: &[&str]) -> Value {
    let id = "https://riffle.gg/contracts/engine/observation/observation.schema.json";
    let mut schema = crate::schema::contract::<Contract>(id, "Observation encoding");
    schema["properties"]["game"]["enum"] = json!(games);
    schema
}

/// The tables in the order an observation holds them, each with the name it goes by.
#[cfg(feature = "schema")]
fn in_order(schema: &mut schemars::Schema) {
    let named = TABLES
        .map(|name| json!({"$ref": "#/$defs/Layout", "properties": {"name": {"const": name}}}));
    schema.insert("prefixItems".into(), json!(named));
    schema.insert("items".into(), json!(false));
    schema.insert("minItems".into(), json!(TABLES.len()));
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    const ONE: ObjectId = ObjectId(1);

    #[test]
    fn each_kind_of_decision_and_option_is_numbered_as_json_names_it() {
        let tag = |value: Value| match value {
            Value::String(name) => name,
            Value::Object(fields) => fields.keys().next().unwrap().clone(),
            _ => unreachable!("a kind is named by a string or an object's one key"),
        };
        let all_asked = [
            Asked::Priority,
            Asked::Target { of: ONE, slot: 0 },
            Asked::Cost(String::new()),
            Asked::Replacement,
            Asked::Copy,
            Asked::Sacrifice,
            Asked::Give("exile"),
            Asked::X,
            Asked::Way,
            Asked::Mode,
            Asked::Order,
            Asked::Spend,
            Asked::May,
            Asked::Scry(ONE),
            Asked::Surveil(ONE),
            Asked::Search,
            Asked::Choose,
            Asked::Mana,
            Asked::Pitch,
            Asked::Defend(ONE),
            Asked::Arsenal,
            Asked::Colour,
            Asked::Mulligan,
            Asked::Bottom,
            Asked::Attack(ONE),
            Asked::Block(ONE),
            Asked::Assign {
                from: ONE,
                to: Target::Player(0),
            },
            Asked::Discard,
            Asked::Pick { round: 0, pick: 0 },
        ];
        for one in &all_asked {
            let named = tag(serde_json::to_value(one).unwrap());
            assert_eq!(ASKED[asked(one).0], named);
        }
        let all_choices = [
            Choice::Pass,
            Choice::PlayLand {
                card: ONE,
                back: true,
            },
            Choice::Cast {
                card: ONE,
                alternative: Some("flashback".to_owned()),
                back: false,
                fused: true,
            },
            Choice::Activate {
                source: ONE,
                ability: 2,
            },
            Choice::TurnFaceUp {
                card: ONE,
                mana_cost: true,
            },
            Choice::Target(Target::Player(1)),
            Choice::Object(ONE),
            Choice::Yes,
            Choice::No,
            Choice::PayAutomatically,
            Choice::Mana(3),
            Choice::Keep,
            Choice::Mulligan,
            Choice::Number(4),
            Choice::Item(5),
        ];
        for one in &all_choices {
            let named = tag(serde_json::to_value(one).unwrap());
            assert_eq!(CHOICES[choice(one).0], named);
        }
        assert_eq!(
            choice(&all_choices[2]).4,
            2 + 4,
            "an alternative cost and both halves"
        );
        assert_eq!(choice(&all_choices[3]).2, 2, "an ability by its place");
    }

    #[test]
    fn a_name_is_hashed_as_fnv_1a_publishes_it() {
        // FNV-1a's published 32-bit values: "a" is 0xe40c292c and "foobar" 0xbf9cf968.
        assert_eq!(name("a"), i32::from_ne_bytes(0xe40c_292c_u32.to_ne_bytes()));
        assert_eq!(
            name("foobar"),
            i32::from_ne_bytes(0xbf9c_f968_u32.to_ne_bytes())
        );
        assert_eq!(name(""), 0);
    }
}
