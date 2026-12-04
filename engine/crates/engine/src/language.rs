//! The behaviour language: an item's rules as data the interpreter executes.
//!
//! A behaviour is the values an item is printed with and a list of abilities. An ability is
//! a tree: what it costs, what it targets, when it triggers, and what it does, each part
//! written with the same few selectors, filters, and amounts. Nothing here executes; the
//! types are the grammar, and `engine/contracts/behaviours/behaviour.schema.json` is
//! written from them for other languages. Every map is ordered and every number is whole,
//! so a behaviour means the same thing in every build.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::derive::Chars;

/// The version of the language these types define.
pub const VERSION: &str = "0.2.0";

/// Derive what every type of the language derives. A behaviour is read once and shared, so
/// the uneven sizes of a tree's branches cost nothing a box would save.
macro_rules! grammar {
    ($($item:item)*) => {$(
        #[allow(clippy::large_enum_variant)]
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        $item
    )*};
}

grammar! {

/// One item's behaviour as a release holds it: the behaviour, and how far it is trusted.
#[serde(deny_unknown_fields)]
pub struct Document {
    pub language_version: String,
    pub item_id: String,
    #[serde(default)]
    pub face: u8,
    pub source: Source,
    pub status: Status,
    /// The last tested behaviour, carried over a rewording that cannot yet be read.
    #[serde(default)]
    pub carried: bool,
    /// The scenarios this behaviour passes.
    #[serde(default)]
    pub tests: Vec<String>,
    pub behaviour: Arc<Behaviour>,
}

/// Where a behaviour came from.
#[derive(Copy, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Parsed,
    #[serde(rename = "hand-written")]
    HandWritten,
    /// The language cannot yet express the item.
    NeedsEngineChange,
}

/// How far a behaviour is trusted, lowest first.
#[derive(Copy, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// It exists: a parser produced it or a person wrote it.
    #[serde(alias = "parsed")]
    Written,
    /// The interpreter accepts it.
    Executes,
    /// It passes a scenario.
    Tested,
}

/// The values an object is printed with, and its abilities.
#[derive(Default)]
#[serde(deny_unknown_fields)]
pub struct Behaviour {
    pub name: String,
    /// The mana cost, as symbols in braces: `{1}{G}`, `{X}{R}`, `{W/U}`, `{2/W}`, `{G/P}`,
    /// `{S}`. An item with none has no cost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(regex(pattern = r"^(\{([0-9]+|[WUBRGCXS]|[WUBRG]/[WUBRGP]|2/[WUBRG])\})*$")))]
    pub cost: Option<String>,
    /// The colours, where the cost does not give them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colours: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supertypes: Vec<String>,
    pub types: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtypes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toughness: Option<i32>,
    /// The loyalty counters a planeswalker enters with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loyalty: Option<u32>,
    /// The defense counters a battle enters with in Magic; in Flesh and Blood, what the
    /// card adds to the defense of a chain link it defends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defense: Option<u32>,
    /// The generic mana a card in hand makes when it is given up to pay a cost: Flesh and
    /// Blood's pitch, its resource points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch: Option<u32>,
    /// The life a player starts the game with when this card is their hero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub life: Option<u32>,
    /// The number of cards a player whose hero this is draws up to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intellect: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub abilities: Vec<Arc<Ability>>,
    /// The other face of a double-faced card, which the permanent has once transformed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back: Option<Arc<Behaviour>>,
    /// What the other face is to the card: a face it transforms into unless said.
    #[serde(default, skip_serializing_if = "BackKind::transforms")]
    pub back_kind: BackKind,
    #[serde(skip)]
    pub(crate) worked: Worked,
}

/// What a card's other face is to it.
#[derive(Copy, Default, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BackKind {
    /// The face a double-faced permanent transforms into.
    #[default]
    Transforms,
    /// A face a modal double-faced card may be cast or played as instead of its front.
    Modal,
    /// The half a flip card's permanent shows once it is flipped. It repeats the card's
    /// mana cost, which the flipped permanent keeps.
    Flips,
    /// An Adventurer card's Adventure: an instant or sorcery it may be cast as from a hand.
    Adventure,
    /// A split card's second half. Either half may be cast from a hand; everywhere but on
    /// the stack the card has both halves' characteristics together, but for its name,
    /// which is its first half's.
    Split,
    /// The half of a melded permanent's face this card holds: the whole face is written on
    /// the card of the pair whose ability melds them, and the permanent shows it once they
    /// are melded (713).
    Melds,
}

/// One ability.
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Ability {
    /// A word the game's rules give meaning to, such as `haste` or `flash`, with what the
    /// word is followed by: a cost (`ward {2}`, `equip {1}`), a number (`toxic 1`), or
    /// what it is from or of (`protection` from red, a kind of landwalk).
    Keyword {
        keyword: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cost: Option<Cost>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        amount: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filter: Option<Filter>,
    },
    /// What an instant or sorcery does as it resolves. With modes, the modes chosen as it
    /// is cast add their targets after these and their effects after these.
    Spell {
        #[serde(default)]
        targets: Vec<TargetSpec>,
        #[serde(default)]
        effects: Vec<Effect>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        modes: Option<Modes>,
    },
    /// What a permanent spell targets as it is cast and is attached to as it resolves.
    Enchant { target: TargetSpec },
    /// "Cost: effect." It is a mana ability when it has no target and could add mana.
    Activated {
        cost: Cost,
        #[serde(default)]
        targets: Vec<TargetSpec>,
        effects: Vec<Effect>,
        /// The zone the object is in when the ability may be activated.
        #[serde(default)]
        zone: Zone,
        /// Only when its controller could cast a sorcery: in Flesh and Blood, an action
        /// ability.
        #[serde(default)]
        sorcery: bool,
        /// At most once each turn.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        once_per_turn: bool,
        /// Only while this holds.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        condition: Option<Condition>,
        /// A special action (116): once its cost is paid it is done at once, without using
        /// the stack.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        special: bool,
    },
    /// "When, whenever, or at": put on the stack the next time a player would get priority.
    /// One that triggers on mana being made and only adds mana resolves at once instead.
    Triggered {
        when: Trigger,
        /// The zone the object must be in for the ability to trigger, where it works from
        /// another zone than the battlefield: suspend from exile, an emblem from the command
        /// zone. Unless said, it works from the battlefield, and an object that has moved
        /// out of view is also asked about its own move.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        zone: Option<Zone>,
        /// An "if" checked both when the event happens and as the ability resolves.
        #[serde(default)]
        condition: Option<Condition>,
        #[serde(default)]
        targets: Vec<TargetSpec>,
        effects: Vec<Effect>,
    },
    /// An ability that is simply true while the object is in the zone it works from.
    Static {
        /// Where the ability works; the battlefield unless said.
        #[serde(default)]
        zone: Zone,
        /// Whether it defines the object's own characteristics, and so works everywhere
        /// and applies before other effects of its layer.
        #[serde(default)]
        characteristic_defining: bool,
        #[serde(default)]
        condition: Option<Condition>,
        effect: StaticEffect,
    },
    /// A cost that may be paid in place of the mana cost, perhaps from another zone.
    AlternativeCost {
        name: String,
        cost: Cost,
        /// The zone the spell is cast from this way.
        #[serde(default = "hand")]
        from: Zone,
        /// Only for a card that an effect has given leave to be cast this way, from the turn
        /// the leave begins (`permit` on exiling), or that an effect casts this way as it
        /// resolves; never otherwise.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        permitted: bool,
        /// Only when its controller could cast a sorcery, whatever the card's type.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        sorcery: bool,
        /// The spell is cast face down (708), as a nameless 2/2 creature.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        face_down: Option<FaceDown>,
    },
    /// A cost paid on top of whichever cost is paid: required, or chosen as the spell is
    /// cast.
    AdditionalCost {
        name: String,
        cost: Cost,
        #[serde(default)]
        optional: bool,
        /// It may be paid any number of times, as replicate's is.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        repeat: bool,
    },
    /// A cost its controller may pay, while it is a face-down permanent, to turn it face up
    /// as a special action (116.2b): morph's and disguise's.
    TurnFaceUp {
        cost: Cost,
        /// What happens as it is turned face up this way, as megamorph's +1/+1 counter.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        effects: Vec<Effect>,
    },
}

/// How a card is face down (708): a nameless 2/2 creature with no other characteristics,
/// and with ward {2} for one that was cloaked or cast disguised.
#[derive(Copy, Default, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FaceDown {
    #[default]
    Plain,
    Ward,
}

/// The modes of a modal spell, and how many of them its controller chooses.
#[serde(deny_unknown_fields)]
pub struct Modes {
    #[serde(default = "one")]
    pub at_least: u32,
    #[serde(default = "one")]
    pub at_most: u32,
    pub modes: Vec<Mode>,
    /// The name of an additional cost that, once its controller chooses to pay it, has
    /// every mode chosen, as entwine does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all_with: Option<String>,
}

/// One mode. Its effects count its own targets from zero.
#[serde(deny_unknown_fields)]
pub struct Mode {
    #[serde(default)]
    pub targets: Vec<TargetSpec>,
    pub effects: Vec<Effect>,
}

/// A place a card can be.
#[derive(Copy, Default, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    Library,
    Hand,
    #[default]
    Battlefield,
    Graveyard,
    Stack,
    Exile,
    Command,
    /// Where a card given up for mana waits until its owner's turn ends: Flesh and Blood's
    /// pitch zone.
    Pitch,
    /// A hidden zone of one card that its owner may play from: Flesh and Blood's arsenal.
    Arsenal,
    /// The cards a player has outside the game, such as a sideboard (400.11). It is no zone
    /// of the game's, and only a rule or an effect that brings a card in reaches it.
    Sideboard,
}

/// What a static ability does.
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum StaticEffect {
    /// Changes the characteristics or the controller of the objects it affects.
    Continuous {
        affects: Selector,
        modify: Vec<Modification>,
    },
    /// Watches for an event and changes it before it happens.
    Replacement(Replacement),
    /// Makes spells cost more.
    CostIncrease { spells: Filter, mana: String },
    /// Makes spells cost less, never below nothing: once, or once for each object that
    /// passes `per`. A spell's own reduction works from the stack, as affinity does.
    CostReduction {
        spells: Filter,
        mana: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        per: Option<Filter>,
    },
    /// Stops players from casting spells and from activating abilities that are not mana
    /// abilities.
    NoSpellsOrAbilities,
    /// Lets the spell's cost be paid in part with objects of its controller's that pass the
    /// filter, each given as said paying for one generic mana or, with `colours`, for one
    /// mana of one of its colours: convoke (702.51) and improvise tap them, delve (702.66)
    /// exiles them. It works on the spell as it is cast.
    PaidBy {
        give: Give,
        #[serde(default)]
        filter: Filter,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        colours: bool,
    },
}

/// How an object is given to pay for mana.
#[derive(Copy, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Give {
    Tap,
    Exile,
}

/// One change a continuous effect makes. The kind of change decides the layer it is applied
/// in, and so its order among every other effect. An amount that names `it` is worked out
/// for each affected object.
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Modification {
    /// The affected object is controlled by this player.
    Control(Selector),
    /// One word of the object's text and type line is read as another: a colour word, a
    /// land type, or a creature type.
    ChangeText { from: String, to: String },
    /// The object's land types become these: it loses its other land types and the
    /// abilities its own text gave it.
    SetLandTypes(Vec<String>),
    /// The object's types become these, and it keeps no other.
    SetTypes(Vec<String>),
    AddTypes(Vec<String>),
    /// The object's subtypes become these; it keeps only its land types beside them.
    SetSubtypes(Vec<String>),
    AddSubtypes(Vec<String>),
    AddSupertypes(Vec<String>),
    SetColours(Vec<String>),
    AddColours(Vec<String>),
    LoseAllAbilities,
    /// The object loses the keywords named.
    Lose(Vec<String>),
    Gain(Vec<Arc<Ability>>),
    /// Power and toughness as the object's own text defines them.
    DefinePowerToughness(Amount, Amount),
    /// Base power and toughness are set to these.
    SetPowerToughness(Amount, Amount),
    /// Power and toughness are changed by these.
    AddPowerToughness(Amount, Amount),
    SwitchPowerToughness,
    /// Defense is changed by this: Flesh and Blood's modified defense.
    AddDefense(Amount),
}

/// An event watched for, and what happens in its place.
#[serde(deny_unknown_fields)]
pub struct Replacement {
    pub event: Replaced,
    pub with: Instead,
}

/// The events a replacement or prevention effect can watch for.
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Replaced {
    /// Damage: from a source matching the filter, to what the selector picks out, and
    /// combat damage or not, each only where given.
    Damage {
        #[serde(default)]
        source: Option<Filter>,
        #[serde(default)]
        to: Option<Selector>,
        #[serde(default)]
        combat: Option<bool>,
    },
    /// Tokens that would be created under a player's control.
    Tokens {
        #[serde(default)]
        controller: Option<Who>,
    },
    /// An object that would move between zones.
    Move {
        what: Selector,
        #[serde(default)]
        from: Option<Zone>,
        #[serde(default)]
        to: Option<Zone>,
    },
    /// A card a player would discard.
    Discard { what: Selector },
    /// A card a player would draw.
    Draw {
        #[serde(default)]
        who: Option<Who>,
    },
    /// Life a player would gain.
    GainLife {
        #[serde(default)]
        who: Option<Who>,
    },
    /// Counters that would be put on what the selector picks out.
    Counters {
        on: Selector,
        #[serde(default)]
        counter: Option<String>,
    },
    /// An object that would be destroyed.
    Destroy { what: Selector },
    /// A permanent that would untap as its controller's untap step has it do.
    Untap { what: Selector },
    /// A step or phase that would begin.
    Begin {
        step: String,
        #[serde(default)]
        whose: Option<Who>,
    },
}

/// What a replacement makes of the event.
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Instead {
    /// The amount or the count is multiplied.
    Times(u32),
    /// The amount or the count is changed by this much, never below nothing.
    Plus(i32),
    /// The object goes to this zone.
    Zone(Zone),
    /// The object enters tapped.
    Tapped,
    /// The object enters showing its other face.
    Transformed,
    /// The object enters with counters, the number worked out as it enters.
    Counters { kind: String, count: Amount },
    /// The object's controller may have it enter as a copy of an object matching the
    /// filter, with the changes named, which become part of what it is a copy of.
    CopyOf {
        filter: Filter,
        #[serde(default)]
        except: Vec<Modification>,
    },
    /// The event does not happen: the damage is prevented, the step is skipped, the
    /// permanent stays tapped.
    Nothing,
    /// Up to this much of the damage is prevented, and the effect is used up as it is.
    Prevent(u32),
    /// The permanent is not destroyed: it is tapped, its damage is removed, and it leaves
    /// combat.
    Regenerate,
    /// These effects happen in place of the event.
    Effects(Vec<Effect>),
}

/// What makes a triggered ability trigger.
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Trigger {
    /// An object moves between zones. An ability that watches something leave the
    /// battlefield sees the game as it was just before.
    Moves {
        what: Selector,
        #[serde(default)]
        from: Option<Zone>,
        #[serde(default)]
        to: Option<Zone>,
    },
    /// This spell is cast: an ability of the spell itself, which triggers on the stack. The
    /// event's amount is the number of spells cast before it this turn.
    CastThis {},
    /// A player casts a spell.
    Casts {
        #[serde(default)]
        who: Option<Who>,
        #[serde(default)]
        what: Filter,
    },
    /// A step or phase begins.
    Begins {
        step: String,
        #[serde(default)]
        whose: Option<Who>,
    },
    /// A creature attacks.
    Attacks { what: Selector },
    /// A creature blocks.
    Blocks { what: Selector },
    /// An attacking creature becomes blocked.
    Blocked { what: Selector },
    /// Damage is dealt: by a source, to something, and combat damage or not, each only
    /// where given.
    Damage {
        #[serde(default)]
        source: Option<Selector>,
        #[serde(default)]
        to: Option<Selector>,
        #[serde(default)]
        combat: Option<bool>,
    },
    GainsLife {
        #[serde(default)]
        who: Option<Who>,
    },
    LosesLife {
        #[serde(default)]
        who: Option<Who>,
    },
    Draws {
        #[serde(default)]
        who: Option<Who>,
    },
    /// A player discards a card: one the selector picks out, where given. The card that
    /// was discarded is asked too, wherever it went.
    Discards {
        #[serde(default)]
        who: Option<Who>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        what: Option<Selector>,
    },
    /// A face-down permanent is turned face up.
    TurnedFaceUp { what: Selector },
    /// A permanent's level becomes this number: a Class's level (717).
    Levels { what: Selector, level: u32 },
    /// A player takes the designation of this name, such as the initiative, even one they
    /// already have.
    Takes {
        name: String,
        #[serde(default)]
        who: Option<Who>,
    },
    /// The venture marker on this dungeon moves into its room of this number, the top room
    /// being 0. The ability is the room: `next` lists the rooms its arrows lead to, and a
    /// room with none is a bottommost room (309.4).
    Room {
        room: u32,
        #[serde(default)]
        next: Vec<u32>,
    },
    /// A permanent becomes tapped.
    Tapped { what: Selector },
    /// A permanent is tapped for mana.
    TappedForMana { what: Selector },
    /// An object becomes the target of a spell or ability, one a player named controls.
    Targeted {
        what: Selector,
        #[serde(default)]
        by: Option<Who>,
    },
    /// Counters are put on an object.
    CountersPut {
        what: Selector,
        #[serde(default)]
        counter: Option<String>,
        /// The object had fewer counters of the kind than this and now has at least this
        /// many, as a Saga's chapter asks of its lore counters.
        #[serde(default)]
        reaching: Option<u32>,
    },
    /// Counters are removed from an object; with `last`, the last of their kind on it.
    CountersRemoved {
        what: Selector,
        #[serde(default)]
        counter: Option<String>,
        #[serde(default)]
        last: bool,
    },
}

/// Whose: measured from the controller of the ability that asks.
#[derive(Copy, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Who {
    You,
    Opponent,
}

/// Something that must hold.
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Condition {
    /// The spell was cast with the named alternative or additional cost.
    CastWith(String),
    /// The number of counters of a kind on the selected object is within the bounds. An
    /// object that has left the battlefield is judged as it last was there.
    Counters {
        of: Selector,
        counter: String,
        #[serde(default)]
        at_least: u32,
        #[serde(default)]
        at_most: Option<u32>,
    },
    /// The controller controls at least this many objects matching the filter.
    Controls {
        filter: Filter,
        #[serde(default = "one")]
        at_least: u32,
    },
    /// An amount is within the bounds given.
    Is {
        amount: Amount,
        #[serde(default)]
        at_least: Option<Amount>,
        #[serde(default)]
        at_most: Option<Amount>,
    },
    /// Every object the selector picks out passes the filter, and it picks at least one.
    Matches { what: Selector, filter: Filter },
    /// It is the controller's turn.
    YourTurn,
    /// The spell the ability is on is resolving, and has not yet left the stack.
    Resolving,
    /// A player named, or any player, was dealt damage this turn.
    Damaged {
        #[serde(default)]
        who: Option<Who>,
    },
    /// The last attack on the combat chain before the object the ability is on has one of
    /// these names: Flesh and Blood's combo.
    LastAttack { names: Vec<String> },
    /// The object the ability is on has leave of this name, as a revealed companion has.
    Permitted(String),
    /// The object's controller has controlled it without a break since it became the
    /// spell or the permanent it is, or the spell it was cast as.
    ControlKept,
    /// It is day, or night (732).
    Day,
    Night,
    Not(Box<Condition>),
    All(Vec<Condition>),
    Any(Vec<Condition>),
}

/// What a cost asks for. Every part named is paid.
#[derive(Default)]
#[serde(default, deny_unknown_fields)]
pub struct Cost {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mana: Option<String>,
    /// Tap the object the ability is on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tap: bool,
    /// Untap the object the ability is on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub untap: bool,
    /// Sacrifice what is selected: `this`, or one of the payer's permanents chosen with
    /// `choose`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sacrifice: Option<Selector>,
    #[serde(skip_serializing_if = "is_zero")]
    pub life: u32,
    /// Discard cards from the payer's hand.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discard: Option<Pick>,
    /// Discard the card the ability is on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub discard_this: bool,
    /// Exile the card the ability is on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub exile_this: bool,
    /// Exile the payer's cards from the zone the filter names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exile: Option<Pick>,
    /// Tap untapped permanents the payer controls.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tap_others: Option<Pick>,
    /// Return permanents the payer controls to their owners' hands.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub return_to_hand: Option<Pick>,
    /// Remove counters from the object the ability is on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remove_counters: Option<Counters>,
    /// Put counters on the object the ability is on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub put_counters: Option<Counters>,
    /// Add this many loyalty counters, or remove them when it is negative. A cost in
    /// loyalty makes the ability a loyalty ability.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loyalty: Option<i32>,
}

/// A number of the payer's objects, chosen by the payer from those that pass the filter.
#[serde(deny_unknown_fields)]
pub struct Pick {
    #[serde(default = "one")]
    pub count: u32,
    /// Objects are picked until their total power is at least this, whatever their count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<u32>,
    #[serde(default)]
    pub filter: Filter,
}

/// A number of counters of a kind.
#[serde(deny_unknown_fields)]
pub struct Counters {
    pub counter: String,
    #[serde(default = "one")]
    pub count: u32,
}

/// What a spell or ability may target, chosen as it is put on the stack.
#[derive(Default)]
#[serde(default, deny_unknown_fields)]
pub struct TargetSpec {
    /// Whether a player may be the target.
    pub players: bool,
    /// The objects that may be the target; none when absent.
    pub objects: Option<Filter>,
    /// "Up to one": the slot may be left without a target.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
}

/// Players and objects, picked out from where the ability stands.
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Selector {
    /// The object the ability is on.
    This,
    /// The ability's controller.
    You,
    /// Each opponent of the controller.
    Opponents,
    /// Every player.
    Players,
    /// The target chosen for the numbered slot.
    Target(usize),
    /// The object this one is attached to.
    Attached,
    /// The object the triggering or replaced event is about.
    EventObject,
    /// The player the event is about.
    EventPlayer,
    /// The source of the damage the event is about.
    EventSource,
    /// The object an effect is now being worked out for: each affected object of a
    /// continuous effect in turn, or each object of `for_each`.
    It,
    /// The player or permanent the object the ability is on is attacking.
    Defending,
    /// The defending player of the object the ability is on: the player it attacks, the
    /// controller of the planeswalker it attacks, or the protector of the battle it attacks.
    DefendingPlayer,
    /// The cards an ability of this object exiled under this name.
    Linked(String),
    /// Every object matching the filter.
    Each(Filter),
    /// One object matching the filter, chosen by the controller without targeting.
    Choose(Filter),
    ControllerOf(Box<Selector>),
    OwnerOf(Box<Selector>),
    /// The top card of the library of each selected player.
    Top(Box<Selector>),
}

/// A test an object passes or fails. Every part named must hold.
#[derive(Default)]
#[serde(default, deny_unknown_fields)]
pub struct Filter {
    /// Where the object is. A selector that gathers objects looks on the battlefield
    /// unless a zone is named; a test of one given object ignores its zone unless one is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zone: Option<Zone>,
    /// The object has at least one of these types.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_types: Vec<String>,
    /// The object has at least one of these subtypes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub subtypes: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub supertypes: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_supertypes: Vec<String>,
    /// The object has at least one of these colours.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub colours: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_colours: Vec<String>,
    /// The object has every one of these keywords.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_keywords: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub controller: Option<Who>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<Who>,
    /// The object is not the one the ability is on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub other: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tapped: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attacking: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocking: Option<bool>,
    /// The object is blocking one the selector picks out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocks: Option<Box<Selector>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<bool>,
    /// The object is attached to one the selector picks out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attached_to: Option<Box<Selector>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub power: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toughness: Option<Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mana_value: Option<Range>,
    /// The object has a counter of this kind on it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counter: Option<String>,
    /// The object does not pass this filter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not: Option<Box<Filter>>,
}

/// Bounds on a number: each one given must hold.
#[derive(Default)]
#[serde(default, deny_unknown_fields)]
pub struct Range {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_least: Option<Amount>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_most: Option<Amount>,
}

/// A whole number, fixed or counted from the game.
#[serde(untagged)]
pub enum Amount {
    Fixed(i32),
    Counted(Box<Counted>),
}

/// A number found by looking at the game.
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Counted {
    /// How many objects match the filter.
    Count(Filter),
    /// The mana value of the selected object.
    ManaValue(Selector),
    Power(Selector),
    Toughness(Selector),
    /// The counters of a kind on the selected objects, or that the selected players have.
    Counters { of: Selector, counter: String },
    /// The life total of the selected player.
    Life(Selector),
    /// The value chosen for X as the spell or ability was put on the stack.
    X,
    /// The number of colours of mana spent to cast the spell the ability is on, or the
    /// spell the permanent was: sunburst's and converge's count.
    ColoursSpent,
    /// The amount of the event: the damage dealt, the life gained, the counters put.
    EventAmount,
    /// The level of the selected permanent: 1 for one that has none (717.2d).
    Level(Selector),
    /// The number of times the spell the ability is on, or the spell the permanent was, was
    /// cast with the additional cost of this name paid.
    Paid(String),
    Sum(Vec<Amount>),
    /// The amount, negated.
    Minus(Amount),
    /// The amount, multiplied.
    Times(Amount, i32),
    /// The least the amount comes to for any object that passes the filter, each named as
    /// `it`; nothing when none passes.
    Least { each: Filter, value: Amount },
}

/// How long a continuous effect from a spell or ability lasts.
#[derive(Copy, Default, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Duration {
    #[default]
    EndOfTurn,
    /// For as long as the object that made it stays on the battlefield.
    WhileOnBattlefield,
    /// Until the controller's next turn begins.
    UntilYourNextTurn,
    Forever,
}

/// One thing a spell or ability does as it resolves.
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Effect {
    /// Deal damage, the object the ability is on being its source unless one is named.
    Damage {
        amount: Amount,
        to: Selector,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<Selector>,
        /// Flesh and Blood's arcane damage, which arcane barrier can prevent.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        arcane: bool,
    },
    Draw {
        #[serde(default = "you")]
        who: Selector,
        #[serde(default = "one_card")]
        count: Amount,
    },
    GainLife {
        #[serde(default = "you")]
        who: Selector,
        amount: Amount,
    },
    LoseLife {
        who: Selector,
        amount: Amount,
    },
    /// Add mana to the controller's pool: symbols in braces, or `{any}` for one mana of a
    /// colour the controller chooses; the whole of it as many times as said.
    AddMana {
        mana: String,
        #[serde(default = "one_card")]
        times: Amount,
    },
    Destroy {
        what: Selector,
        /// "It can't be regenerated."
        #[serde(default)]
        no_regeneration: bool,
    },
    /// Exile objects. With `link`, the object the ability is on remembers what it exiled
    /// under that name. With `until_leaves`, the cards return to where they were when the
    /// object the ability is on leaves the battlefield. With `permit`, each card's owner may
    /// cast it from exile for the alternative cost of that name from the next turn on, as
    /// foretell and plot allow. With `face_down`, the cards are exiled face down.
    Exile {
        what: Selector,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link: Option<String>,
        #[serde(default)]
        until_leaves: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        permit: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        face_down: bool,
    },
    /// Put cards from where they are into another zone: onto the battlefield, into a hand,
    /// or on a library, under their owners' control unless said.
    Return {
        what: Selector,
        #[serde(default)]
        to: Zone,
        #[serde(default)]
        counters: BTreeMap<String, u32>,
        #[serde(default)]
        tapped: bool,
        #[serde(default)]
        under_your_control: bool,
        /// To the bottom of a library, not the top.
        #[serde(default)]
        bottom: bool,
    },
    /// Put counters on objects or give them to players.
    PutCounters {
        what: Selector,
        counter: String,
        #[serde(default = "one_card")]
        count: Amount,
    },
    RemoveCounters {
        what: Selector,
        counter: String,
        #[serde(default = "one_card")]
        count: Amount,
    },
    CreateTokens {
        #[serde(default = "one_card")]
        count: Amount,
        token: Arc<Behaviour>,
        #[serde(default)]
        tapped: bool,
    },
    /// Create tokens that are copies of an object.
    CopyTokens {
        of: Selector,
        #[serde(default = "one_card")]
        count: Amount,
        #[serde(default)]
        except: Vec<Modification>,
    },
    /// Start a continuous effect on the objects selected now.
    Continuous {
        affects: Selector,
        modify: Vec<Modification>,
        #[serde(default)]
        duration: Duration,
    },
    Tap {
        what: Selector,
    },
    Untap {
        what: Selector,
    },
    /// Do the effects only if the condition holds as the ability resolves.
    If {
        condition: Condition,
        then: Vec<Effect>,
        #[serde(default)]
        otherwise: Vec<Effect>,
    },
    /// Each selected player sacrifices permanents of their choice that pass the filter.
    Sacrifice {
        #[serde(default = "you")]
        who: Selector,
        #[serde(default)]
        what: Filter,
        #[serde(default = "one_card")]
        count: Amount,
    },
    /// The controller sacrifices the selected permanents, those of them the controller
    /// controls.
    SacrificeThese {
        what: Selector,
    },
    Discard {
        who: Selector,
        #[serde(default = "one_card")]
        count: Amount,
        #[serde(default)]
        random: bool,
    },
    /// Put cards from the top of a library into its owner's graveyard.
    Mill {
        who: Selector,
        count: Amount,
    },
    /// Look at cards from the top of the library and put any of them on the bottom.
    Scry {
        count: Amount,
    },
    /// Look at cards from the top of the library and put any of them into the graveyard.
    Surveil {
        count: Amount,
    },
    /// Search the controller's library for a card that passes the filter, put it where
    /// said, and shuffle.
    Search {
        filter: Filter,
        #[serde(default = "hand")]
        to: Zone,
        #[serde(default)]
        tapped: bool,
        /// Only among this many cards from the top of the library.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        top: Option<Amount>,
        /// The counters the card is put onto the battlefield with.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        counters: BTreeMap<String, u32>,
        /// What happens to the card found, which the effects name as `it`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        then: Vec<Effect>,
    },
    Shuffle {
        #[serde(default = "you")]
        who: Selector,
    },
    /// Counter a spell or ability, unless its controller pays a cost when one is given.
    Counter {
        what: Selector,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unless: Option<Cost>,
    },
    /// Copy a spell, as many times as said; its controller may choose new targets for
    /// each copy.
    CopySpell {
        what: Selector,
        #[serde(default = "one_card")]
        count: Amount,
    },
    /// Each of two creatures deals damage equal to its power to the other.
    Fight {
        one: Selector,
        other: Selector,
    },
    Attach {
        what: Selector,
        to: Selector,
    },
    Transform {
        what: Selector,
    },
    /// Turn a flip card's permanent so that its flipped half is up, for good.
    FlipCard {
        what: Selector,
    },
    /// The next time each selected permanent would be destroyed this turn, it regenerates.
    Regenerate {
        what: Selector,
    },
    /// Prevent damage that would be dealt this turn to what is selected: the next damage up
    /// to the amount, or all of it when no amount is given.
    Prevent {
        to: Selector,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        amount: Option<Amount>,
    },
    /// Make a triggered ability that triggers once, the next time its event happens. It
    /// keeps the targets and the event of the ability that made it.
    Delayed {
        when: Trigger,
        effects: Vec<Effect>,
        /// Whether it is forgotten when the turn ends without its event.
        #[serde(default)]
        this_turn: bool,
    },
    /// Do the effects once for each object or player selected, which they name as `it`.
    ForEach {
        what: Selector,
        effects: Vec<Effect>,
    },
    /// The controller may do the effects.
    May {
        effects: Vec<Effect>,
    },
    /// Do the effects unless the selected player pays the cost, as many times over as
    /// `times` says when it is given.
    Unless {
        who: Selector,
        cost: Cost,
        effects: Vec<Effect>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        times: Option<Amount>,
    },
    /// Flip a coin.
    Flip {
        #[serde(default)]
        won: Vec<Effect>,
        #[serde(default)]
        lost: Vec<Effect>,
    },
    /// The selected players lose the game.
    Lose {
        who: Selector,
    },
    /// The controller chooses any number of permanents and players that have counters,
    /// and gives each one more counter of each kind it already has.
    Proliferate {},
    /// The controller casts each selected card without paying its mana cost (118.9), from
    /// wherever it is and whatever its type, as the effect resolves. A card that cannot be
    /// cast so stays where it is.
    CastFree {
        what: Selector,
        /// Cast it showing its other face, as a defeated Siege is.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        back: bool,
    },
    /// The controller casts each selected card for its alternative cost of this name, from
    /// wherever it is and whatever its type, as the effect resolves: madness and suspend.
    Cast { what: Selector, way: String },
    /// Put the top cards of the controller's library onto the battlefield face down, each a
    /// 2/2 creature its controller may turn face up for its mana cost if it is a creature
    /// card: manifest (701.40), and with ward {2}, cloak (701.58).
    Manifest {
        #[serde(default = "one_card")]
        count: Amount,
        #[serde(default)]
        face_down: FaceDown,
        /// Look at this many cards from the top and manifest `count` of them, the controller
        /// choosing; the rest are put into the graveyard: manifest dread (701.62).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        among: Option<Amount>,
    },
    /// The controller gets an emblem with these abilities (114): an object in the command
    /// zone that is no card, works from there, and stays for the rest of the game. Its
    /// abilities say they work from the command zone.
    Emblem { abilities: Vec<Arc<Ability>> },
    /// The selected player takes the designation of this name from whoever has it, as
    /// Magic's monarch (726). The game's rules give a designation as an emblem with its
    /// abilities, which one player has at a time.
    Designate {
        name: String,
        #[serde(default = "you")]
        who: Selector,
    },
    /// This permanent's level becomes this number (717.2a).
    Level { to: u32 },
    /// Exile this permanent and the one of the pair named that the controller owns and
    /// controls, and meld them: they enter the battlefield as one permanent, showing the
    /// melded face this card holds (701.42). With no such pair, nothing happens.
    Meld { with: String },
    /// The controller ventures into the dungeon (701.49): with none of theirs in the command
    /// zone, they bring in one of the dungeons named, which the game's rules give, and put
    /// its venture marker on its top room; otherwise the marker moves to the next room, the
    /// controller choosing where an arrow forks. From a bottommost room, the dungeon is
    /// completed and a new one is brought in.
    Venture { dungeons: Vec<String> },
    /// Goad the selected creatures (701.15): until the controller's next turn, each attacks
    /// each combat if able, and a player other than a goading player if able.
    Goad { what: Selector },
    /// Do the effects with a replacement effect of their own, which is applied to the
    /// events they make before any other (614.15): a self-replacement effect.
    Replacing {
        replacement: Replacement,
        effects: Vec<Effect>,
    },
    /// Exile cards from the top of the controller's library until a nonland card is
    /// exiled whose mana value is at most `most`, or less than the object the ability is
    /// on when no amount is given. The controller may cast it without paying its mana
    /// cost; with `or_hand`, one not cast is put into their hand. The other exiled cards go
    /// on the bottom of the library in a random order: cascade (702.85) and discover
    /// (701.57).
    Cascade {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        most: Option<Amount>,
        #[serde(default)]
        or_hand: bool,
    },
    /// The object the ability is on attacks, as the game's rules have it: in Flesh and
    /// Blood the ability is an attack-proxy, and its source becomes the attack of a new
    /// chain link.
    Attack {},
    /// Each selected player banishes a card at random from their hand face down, and it
    /// returns to their hand as the end phase begins: Flesh and Blood's intimidate. The
    /// player the object the ability is on attacks unless said.
    Intimidate {
        #[serde(default = "defending_player")]
        who: Selector,
    },
}

}

impl BackKind {
    fn transforms(&self) -> bool {
        *self == BackKind::Transforms
    }
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Written => "written",
            Status::Executes => "executes",
            Status::Tested => "tested",
        }
    }
}

/// What a behaviour's values come to as characteristics, and whether a card with them may
/// trigger from outside the battlefield, worked out on first use. Equal behaviours come to
/// the same, so it takes no part in comparing or printing them: a behaviour shared by games
/// on several threads is worked out whenever one of them first asks.
#[derive(Clone, Default)]
pub(crate) struct Worked {
    chars: OnceLock<Chars>,
    elsewhere: OnceLock<bool>,
}

impl PartialEq for Worked {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for Worked {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Worked")
    }
}

impl Behaviour {
    /// The characteristics these values give, before any effect and under no one's
    /// control.
    pub(crate) fn chars(&self) -> &Chars {
        self.worked
            .chars
            .get_or_init(|| crate::derive::printed(self))
    }

    /// Whether a card with these values has, on either face and with what its keywords
    /// stand for, a triggered ability that works from a zone other than the battlefield, or
    /// a replacement effect that works from a graveyard, as dredge's does.
    pub(crate) fn works_elsewhere(&self, keywords: fn(&Chars, &mut Vec<Arc<Ability>>)) -> bool {
        *self.worked.elsewhere.get_or_init(|| {
            let faces = std::iter::once(self).chain(self.back.as_deref());
            faces.into_iter().any(|face| {
                let chars = face.chars();
                let mut abilities = chars.abilities.to_vec();
                keywords(chars, &mut abilities);
                abilities.iter().any(|ability| match &**ability {
                    Ability::Triggered {
                        zone: Some(zone), ..
                    } => *zone != Zone::Battlefield,
                    Ability::Static {
                        zone: Zone::Graveyard,
                        effect: StaticEffect::Replacement(_),
                        ..
                    } => true,
                    _ => false,
                })
            })
        })
    }

    /// The characteristics these values give, before any effect, under a player's control.
    pub(crate) fn held_by(&self, controller: crate::state::PlayerId) -> Chars {
        Chars {
            controller,
            ..self.chars().clone()
        }
    }

    /// A copy that shares nothing with this one. Threads that play with one copy all
    /// count their references to it in the same place and wait on one another to do so;
    /// a thread with a copy of its own waits on no one.
    pub fn unshared(&self) -> Self {
        let written = serde_json::to_value(self).expect("a behaviour is JSON");
        serde_json::from_value(written).expect("a behaviour reads back")
    }
}

fn hand() -> Zone {
    Zone::Hand
}

fn one() -> u32 {
    1
}

fn is_zero(number: &u32) -> bool {
    *number == 0
}

fn defending_player() -> Selector {
    Selector::DefendingPlayer
}

fn you() -> Selector {
    Selector::You
}

fn one_card() -> Amount {
    Amount::Fixed(1)
}

impl Ability {
    /// A keyword with nothing after it.
    pub fn keyword_of(word: &str) -> Self {
        Ability::Keyword {
            keyword: word.to_owned(),
            cost: None,
            amount: None,
            filter: None,
        }
    }

    /// Whether this is a mana ability: an activated ability without a target that could
    /// add mana and costs no loyalty, or a triggered one that triggers on mana being made
    /// and could add mana.
    pub fn is_mana(&self) -> bool {
        let adds = |effects: &[Effect]| effects.iter().any(|e| matches!(e, Effect::AddMana { .. }));
        match self {
            Ability::Activated {
                cost,
                targets,
                effects,
                ..
            } => targets.is_empty() && cost.loyalty.is_none() && adds(effects),
            Ability::Triggered {
                when: Trigger::TappedForMana { .. },
                targets,
                effects,
                ..
            } => targets.is_empty() && adds(effects),
            _ => false,
        }
    }

    /// The keyword, when the ability is one.
    pub fn keyword(&self) -> Option<&str> {
        match self {
            Ability::Keyword { keyword, .. } => Some(keyword),
            _ => None,
        }
    }
}

impl Amount {
    pub fn counted(counted: Counted) -> Self {
        Amount::Counted(Box::new(counted))
    }
}

/// The word for one mana of a colour the player chooses.
pub const ANY: &str = "{any}";

/// Read a behaviour document from its JSON, and check that the interpreter accepts it.
pub fn read(json: &str) -> Result<Document, String> {
    let document: Document = serde_json::from_str(json).map_err(|error| error.to_string())?;
    if document.language_version != VERSION {
        let version = &document.language_version;
        return Err(format!(
            "{} is written in language {version}, not {VERSION}",
            document.item_id
        ));
    }
    let written = serde_json::to_value(&document.behaviour).map_err(|error| error.to_string())?;
    let mut problems = Vec::new();
    mana_problems(&written, false, &mut problems);
    match problems.first() {
        Some(problem) => Err(format!("{}: {problem}", document.item_id)),
        None => Ok(document),
    }
}

/// Every piece of mana text in a behaviour that the engine cannot read: each `cost` and
/// `mana` that is text is a cost, but for the mana an effect adds.
fn mana_problems(value: &Value, made: bool, problems: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            for (name, inner) in fields {
                match inner {
                    Value::String(text) if name == "mana" && made => {
                        if text != ANY {
                            problems.extend(crate::mana::Mana::parse(text).err());
                        }
                    }
                    Value::String(text) if name == "mana" || name == "cost" => {
                        problems.extend(crate::mana::ManaCost::parse(text).err());
                    }
                    _ => mana_problems(inner, name == "add_mana", problems),
                }
            }
        }
        Value::Array(items) => {
            for inner in items {
                mana_problems(inner, false, problems);
            }
        }
        _ => {}
    }
}

/// The abilities with one word of their text read as another: every colour, type, and
/// subtype an ability names that is the first word becomes the second.
pub(crate) fn reworded(abilities: &[Arc<Ability>], from: &str, to: &str) -> Vec<Arc<Ability>> {
    fn swap(value: &mut Value, from: &str, to: &str) {
        match value {
            Value::String(text) if text == from => *text = to.to_owned(),
            Value::Array(items) => items.iter_mut().for_each(|inner| swap(inner, from, to)),
            Value::Object(fields) => {
                for (name, inner) in fields.iter_mut() {
                    // Names and mana are not words of the kinds a text change may alter.
                    if !matches!(
                        name.as_str(),
                        "name" | "mana" | "keyword" | "kind" | "counter"
                    ) {
                        swap(inner, from, to);
                    }
                }
            }
            _ => {}
        }
    }
    let reword = |ability: &Arc<Ability>| {
        let mut written = serde_json::to_value(ability).expect("an ability is JSON");
        swap(&mut written, from, to);
        serde_json::from_value(written).map_or_else(|_| Arc::clone(ability), Arc::new)
    };
    abilities.iter().map(reword).collect()
}
