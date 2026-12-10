//! What resolved spells and abilities leave behind: continuous effects, triggered
//! abilities waiting or delayed, shields, and cards exiled until an object leaves.

use std::sync::Arc;

use super::About;
use super::{ObjectId, PlayerId, Target};
use crate::language::{Ability, Duration, Instead, Modification, Replacement};

/// A continuous effect a resolved spell or ability left behind on one object or player.
#[derive(Clone, Debug)]
pub struct Floating {
    pub source: ObjectId,
    pub controller: PlayerId,
    pub timestamp: u64,
    pub affected: Target,
    /// What it does, with every amount worked out as it began.
    pub modify: Vec<Modification>,
    pub duration: Duration,
}

/// A triggered ability that has triggered and waits to be put on the stack.
#[derive(Clone, Debug)]
pub struct Waiting {
    pub source: ObjectId,
    pub controller: PlayerId,
    pub ability: Arc<Ability>,
    pub about: About,
    /// The targets and X of the ability that made a delayed trigger.
    pub carried: Option<(Vec<Target>, u32)>,
}

/// A triggered ability a resolving spell or ability made, which triggers once.
#[derive(Clone, Debug)]
pub struct Delayed {
    pub source: ObjectId,
    pub controller: PlayerId,
    pub ability: Arc<Ability>,
    pub targets: Vec<Target>,
    pub about: About,
    pub x: u32,
    /// Whether it is forgotten when the turn ends.
    pub this_turn: bool,
}

/// What a shield stands in front of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shielded {
    /// Damage that would be dealt to this.
    Damage(Target),
    /// This permanent being destroyed.
    Destroy(ObjectId),
}

/// A replacement or prevention effect a resolved spell or ability left behind, which lasts
/// until the end of the turn or until it is used up.
#[derive(Clone, Debug)]
pub struct Shield {
    pub number: u64,
    pub source: ObjectId,
    pub controller: PlayerId,
    pub shielded: Shielded,
    pub with: Instead,
}

/// A replacement effect of a resolving spell's or ability's own (614.15), which lasts while
/// the effects it belongs to happen.
#[derive(Clone, Debug)]
pub(crate) struct Own {
    pub number: u64,
    pub source: ObjectId,
    pub controller: PlayerId,
    pub targets: Vec<Target>,
    pub replacement: Replacement,
}

/// Cards exiled until an object leaves the battlefield.
#[derive(Clone, Debug)]
pub struct Returning {
    pub source: ObjectId,
    pub cards: Vec<ObjectId>,
}
