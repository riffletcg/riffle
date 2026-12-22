//! Selectors, filters, amounts, and conditions: how an ability picks out players and
//! objects, counts what is in the game, and tests it.

use super::{Zone, one};
use crate::word::Word;

grammar! {

/// Whose: measured from the controller of the ability that asks.
#[derive(Copy, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Who {
    You,
    Opponent,
    /// The player the object the ability is on is attached to: an Aura's enchanted player.
    Attached,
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
        counter: Word,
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
    /// It is this step of the turn.
    Step(String),
    /// It is day, or night (732).
    Day,
    Night,
    Not(Box<Condition>),
    All(Vec<Condition>),
    Any(Vec<Condition>),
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
    /// One object matching the filter, chosen without targeting by the player the selector
    /// names, as Karn Liberated's target player chooses a card of their hand. The filter is
    /// read from that player's side: `you` in it is the player choosing.
    ChosenBy { who: Box<Selector>, filter: Filter },
    ControllerOf(Box<Selector>),
    OwnerOf(Box<Selector>),
    /// The top card of the library of each selected player.
    Top(Box<Selector>),
    /// The creature the object the ability is on haunts (702.55).
    Haunted,
    /// The objects given to pay the costs of the spell or ability that asks: sacrificed,
    /// exiled, discarded, tapped, or returned, as they were.
    Given,
}

/// A test an object passes or fails. Every part named must hold.
#[derive(Default)]
#[serde(default, deny_unknown_fields)]
pub struct Filter {
    /// Where the object is. A selector that gathers objects looks on the battlefield
    /// unless a zone is named; a test of one given object ignores its zone unless one is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zone: Option<Zone>,
    /// The object may be in any zone, and a selector that gathers objects looks in every
    /// zone: every card, spell, and permanent, as Painter's Servant's effect reaches.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub anywhere: bool,
    /// The object has at least one of these types.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<Word>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_types: Vec<Word>,
    /// The object has at least one of these subtypes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub subtypes: Vec<Word>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub supertypes: Vec<Word>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_supertypes: Vec<Word>,
    /// The object has at least one of these colours.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub colours: Vec<Word>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_colours: Vec<Word>,
    /// The object has at least one of these traits, as the face it shows is printed
    /// with them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub traits: Vec<Word>,
    /// The object has every one of these keywords.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<Word>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_keywords: Vec<Word>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub controller: Option<Who>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<Who>,
    /// The object is not the one the ability is on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub other: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The object has a name of one the selector picks out (201.2).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub same_name: Option<Box<Selector>>,
    /// The object has the card name chosen for the object the ability is on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub named: bool,
    /// The object shares a subtype with one the selector picks out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shares_subtype: Option<Box<Selector>>,
    /// The object has this mark, as a monstrous permanent has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marked: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tapped: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attacking: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocking: Option<bool>,
    /// The object is blocking one the selector picks out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocks: Option<Box<Selector>>,
    /// As an attacker, it has been blocked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked: Option<bool>,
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
    pub counter: Option<Word>,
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
    Counters { of: Selector, counter: Word },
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
    /// The permanents put into a graveyard from the battlefield this turn, as gravestorm
    /// counts them (702.69).
    ToGraveyards,
}

}

impl Selector {
    pub(crate) fn is_you(&self) -> bool {
        *self == Selector::You
    }

    pub(crate) fn is_this(&self) -> bool {
        *self == Selector::This
    }
}

impl Amount {
    pub fn counted(counted: Counted) -> Self {
        Amount::Counted(Box::new(counted))
    }
}

impl From<i32> for Amount {
    fn from(number: i32) -> Self {
        Amount::Fixed(number)
    }
}

impl Filter {
    /// Objects of the type.
    pub fn of_type(kind: &str) -> Self {
        Filter {
            types: vec![Word::new(kind)],
            ..Filter::default()
        }
    }
}
