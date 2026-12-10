//! The behaviour language: an item's rules as data the interpreter executes.
//!
//! A behaviour is the values an item is printed with and a list of abilities. An ability is
//! a tree: what it costs, what it targets, when it triggers, and what it does, each part
//! written with the same few selectors, filters, and amounts. Nothing here executes; the
//! types are the grammar, and `engine/contracts/behaviours/behaviour.schema.json` is
//! written from them for other languages. Every map is ordered and every number is whole,
//! so a behaviour means the same thing in every build. Mana is written as symbols and read
//! once, as the document is read.
//!
//! The grammar is split by part: the document and the values an item is printed with
//! (`document.rs`), abilities and their costs (`ability.rs`), effects (`effect.rs`), triggers
//! and replacements (`trigger.rs`), the selectors, filters, amounts, and conditions every
//! part is written with (`select.rs`), and zones, which a game declares beyond the
//! engine's own (`zone.rs`).

/// Derive what every type of the language derives. A behaviour is read once and shared, so
/// the uneven sizes of a tree's branches cost nothing a box would save.
macro_rules! grammar {
    ($($item:item)*) => {$(
        #[allow(clippy::large_enum_variant)]
        #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        $item
    )*};
}

mod ability;
mod document;
mod effect;
mod select;
mod trigger;
mod zone;

pub(crate) use ability::reworded;
pub use ability::{
    Ability, Cost, Counters, FaceDown, Give, Mode, Modes, Pick, StaticEffect, TargetSpec,
};
#[cfg(feature = "schema")]
pub use document::schema;
pub use document::{BackKind, Behaviour, Document, Source, Status, VERSION, accepts, read};
pub use effect::{Duration, Effect, Exchanged, Modification};
pub use select::{Amount, Condition, Counted, Filter, Range, Selector, Who};
pub use trigger::{Instead, Replaced, Replacement, Trigger};
pub use zone::Zone;
pub(crate) use zone::noted;

fn hand() -> Zone {
    Zone::HAND
}

fn one() -> u32 {
    1
}

fn defending_player() -> Selector {
    Selector::DefendingPlayer
}

fn you() -> Selector {
    Selector::You
}

fn this() -> Selector {
    Selector::This
}

fn one_card() -> Amount {
    Amount::Fixed(1)
}
